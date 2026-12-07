//! The header fields a message gets on its way: `Message-ID`, `Received` and `Date`.

/// A `Message-ID` value (with angle brackets) at `domain`.
pub fn new_message_id(domain: &str) -> String {
    format!("<{}@{domain}>", sid_svc::secret::random_hex(12))
}

/// A `Received` field value for a message that came in over SMTP.
pub fn received_line(
    helo: &str,
    peer_ip: &str,
    hostname: &str,
    tls: bool,
    id: &str,
    alias: &str,
    now: u64,
) -> String {
    let helo: String = helo
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
        .take(100)
        .collect();
    let helo = if helo.is_empty() {
        "unknown".into()
    } else {
        helo
    };
    format!(
        "from {helo} ([{peer_ip}]) by {hostname} with {} id {id} for <{alias}>; {}",
        if tls { "ESMTPS" } else { "ESMTP" },
        rfc2822(now)
    )
}

/// `Sat, 06 Dec 2026 11:49:00 +0000`
pub fn rfc2822(unix: u64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = i64::try_from(unix / 86_400).unwrap_or(0);
    let seconds = unix % 86_400;
    // Civil date from a day count (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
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
        "{}, {day:02} {} {year} {:02}:{:02}:{:02} +0000",
        DAYS[usize::try_from(days.rem_euclid(7)).unwrap_or(0)],
        MONTHS[usize::try_from(month - 1).unwrap_or(0)],
        seconds / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}
