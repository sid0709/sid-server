//! Tests of the service's helpers: query values, annotation budgets, uploads in flight and refusals.

use super::{
    errors::{not_multipart, refusal, storage_full},
    state::Inflight,
    submit::should_drain,
    values::{annotations_json, clip, query_value},
    *,
};

#[test]
fn query_values_are_found_and_decoded() {
    assert_eq!(query_value(Some("key=abc"), "key").as_deref(), Some("abc"));
    assert_eq!(
        query_value(Some("a=1&key=x%7Ey&b=2"), "key").as_deref(),
        Some("x~y")
    );
    assert_eq!(query_value(Some("a=1"), "key"), None);
    assert_eq!(query_value(None, "key"), None);
    assert_eq!(query_value(Some("key=%zz"), "key"), None);
    assert_eq!(query_value(Some("key=%4"), "key"), None);
    assert_eq!(query_value(Some("key"), "key"), None);
    assert_eq!(
        query_value(Some("keyx=1&key=2"), "key").as_deref(),
        Some("2")
    );
}

#[test]
fn columns_and_annotations_are_bounded() {
    assert_eq!(clip("abcdef", 3), "abc");
    assert_eq!(clip("häß", 2), "hä");
    let fields: BTreeMap<String, String> = (0..100)
        .map(|n| (format!("k{n:03}"), "v".repeat(4096)))
        .collect();
    let json = annotations_json(&fields);
    assert!(json.len() <= ANNOTATIONS_MAX, "{}", json.len());
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    let count = parsed.as_object().unwrap().len();
    assert_eq!(count, 3, "three values of 4 KiB fit in 16 KiB");
    assert_eq!(annotations_json(&BTreeMap::new()), "{}");
}

#[test]
fn the_annotation_budget_is_measured_on_the_json_as_stored() {
    // A control character is one byte in the form and six in JSON (`\u0001`).
    let escaped: BTreeMap<String, String> = [
        ("a_big".to_owned(), "\u{1}".repeat(4096)),
        ("b_big".to_owned(), "\u{1}".repeat(4096)),
        ("z_small".to_owned(), "ok".to_owned()),
    ]
    .into_iter()
    .collect();
    let json = annotations_json(&escaped);
    assert!(json.len() <= ANNOTATIONS_MAX, "{}", json.len());
    // The two that cannot fit (24 KiB each as written) are left out; the small one is kept.
    assert_eq!(json, r#"{"z_small":"ok"}"#);

    // Quotes, backslashes and non-ASCII cost what they cost in JSON.
    let mixed: BTreeMap<String, String> = (0..40)
        .map(|n| {
            (
                format!("k{n:02}"),
                format!(
                    "\"quoted\" \\ back\u{7f}\u{1}\n h\u{e9}llo \u{2713} {}",
                    "y".repeat(200)
                ),
            )
        })
        .collect();
    let json = annotations_json(&mixed);
    assert!(json.len() <= ANNOTATIONS_MAX, "{}", json.len());
    let kept: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(kept.as_object().unwrap().len() >= 30);

    // What fits is kept whole and in the order of the names, exactly as JSON writes it.
    let few: BTreeMap<String, String> = [("a", "1"), ("b", "two \"2\"")]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    assert_eq!(annotations_json(&few), serde_json::to_string(&few).unwrap());
}

#[test]
fn a_client_has_only_so_many_uploads_running_and_a_finished_one_makes_room() {
    let inflight = Arc::new(Inflight {
        max: 2,
        table: Mutex::new(HashMap::new()),
    });
    let first = inflight.enter(7).unwrap();
    let second = inflight.enter(7).unwrap();
    assert!(inflight.enter(7).is_none());
    assert!(
        inflight.enter(8).is_some(),
        "another client has its own share"
    );
    drop(first);
    let third = inflight.enter(7).unwrap();
    assert!(inflight.enter(7).is_none());
    drop((second, third));
    assert!(
        inflight.table.lock().unwrap().is_empty(),
        "no entry is kept for a client with nothing running"
    );
}

#[test]
fn a_refused_body_is_only_read_when_that_helps_the_client() {
    let max = 1000;
    let with = |pairs: &[(&str, &str)]| {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.insert(
                axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                axum::http::HeaderValue::from_str(value).unwrap(),
            );
        }
        headers
    };
    assert!(should_drain(&with(&[("content-length", "500")]), max));
    assert!(
        should_drain(&with(&[]), max),
        "no length announced: chunked"
    );
    assert!(!should_drain(&with(&[("content-length", "1001")]), max));
    assert!(!should_drain(
        &with(&[("content-length", "500"), ("expect", "100-continue")]),
        max
    ));
}

#[test]
fn refusals_map_to_the_documented_statuses() {
    let status = |error: IngestError| refusal(error).status.as_u16();
    assert_eq!(status(IngestError::TooLarge), 413);
    assert_eq!(status(IngestError::Timeout), 408);
    assert_eq!(status(IngestError::BadBody), 400);
    assert_eq!(status(IngestError::BadEncoding), 400);
    assert_eq!(status(IngestError::BadMultipart("x")), 400);
    assert_eq!(status(IngestError::NoMinidump), 400);
    assert_eq!(status(IngestError::NotAMinidump), 400);
    assert_eq!(not_multipart().status.as_u16(), 415);
    assert_eq!(storage_full().retry_after, Some(3600));
}
