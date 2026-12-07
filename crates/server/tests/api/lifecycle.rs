//! Deleting and exporting, mail verification and sign-up gates.

use super::*;

#[tokio::test]
async fn deleting_and_exporting_need_the_password_again() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let t = now_millis(&h);
    h.json(
        "POST",
        "/v1/sync/bookmarks",
        Some(&first.access),
        Some(json!({ "records": [record(&random_id(), t, 1)] })),
    )
    .await;
    let wrong = json!({ "auth_key": encode(random_bytes::<32>()) });
    assert_eq!(
        h.json(
            "POST",
            "/v1/account/export",
            Some(&first.access),
            Some(wrong.clone())
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.json(
            "POST",
            "/v1/account/delete",
            Some(&first.access),
            Some(wrong)
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let right = json!({ "auth_key": first.person.auth_key });
    let (status, export) = h
        .json(
            "POST",
            "/v1/account/export",
            Some(&first.access),
            Some(right.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(export["format"], "sid-export-v1");
    assert_eq!(export["account"]["wrapped_ak"], first.person.wrapped_ak);
    assert_eq!(
        export["collections"]["bookmarks"].as_array().unwrap().len(),
        1
    );
    assert_eq!(export["devices"].as_array().unwrap().len(), 1);
    let text = export.to_string();
    assert!(!text.contains(&first.person.auth_key) && !text.contains("auth_hash"));
    assert_eq!(
        h.json(
            "POST",
            "/v1/account/delete",
            Some(&first.access),
            Some(right)
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        h.json("GET", "/v1/account", Some(&first.access), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.login(&first.person, &Kit::new()).await.0,
        StatusCode::UNAUTHORIZED
    );
    // The address can be used for a new account.
    assert_eq!(
        h.json(
            "POST",
            "/v1/accounts",
            None,
            Some(Person::new("kim@example.com").register_body())
        )
        .await
        .0,
        StatusCode::CREATED
    );
}

#[tokio::test]
async fn verification_by_mail_gates_sync_when_required() {
    use sid_server::config::{EmailVerification, SmtpConfig};
    let h = Harness::with(|config| {
        config.email_verification = EmailVerification::Required;
        config.smtp = Some(SmtpConfig {
            url: "smtp://unused".into(),
            from: "Sid <no-reply@example.com>".into(),
        });
        config.public_url = "https://sid.example".into();
    });
    let first = h.register("kim@example.com").await;
    let mails = h.mailer.sent();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "kim@example.com");
    let link = mails[0]
        .text
        .lines()
        .find(|line| line.starts_with("https://sid.example/v1/verify?token="))
        .unwrap();
    let token = link.split("token=").nth(1).unwrap().to_owned();
    // Until the address is confirmed, sync and send-tab answer with the reason.
    let (status, body) = h
        .json("GET", "/v1/sync/bookmarks", Some(&first.access), None)
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("email_unverified"))
    );
    // The mailed page shows a button, and posting the token confirms.
    let request = Request::builder()
        .uri(format!("/v1/verify?token={token}"))
        .body(Body::empty())
        .unwrap();
    let page = h.app.clone().oneshot(request).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let html = String::from_utf8(
        axum::body::to_bytes(page.into_body(), 1 << 20)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains(&token) && html.contains("<form"));
    let form = Request::builder()
        .method("POST")
        .uri("/v1/verify")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(format!("token={token}")))
        .unwrap();
    assert_eq!(
        h.app.clone().oneshot(form).await.unwrap().status(),
        StatusCode::OK
    );
    assert_eq!(
        h.json("GET", "/v1/sync/bookmarks", Some(&first.access), None)
            .await
            .0,
        StatusCode::OK
    );
    // The token works once; a made-up one never.
    assert_eq!(
        h.json("POST", "/v1/verify", None, Some(json!({ "token": token })))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        h.json(
            "POST",
            "/v1/verify",
            None,
            Some(json!({ "token": encode(random_bytes::<32>()) }))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        h.json("GET", "/v1/account", Some(&first.access), None)
            .await
            .1["verified"],
        true
    );
}

#[tokio::test]
async fn sign_up_can_be_closed_or_need_an_invite() {
    let closed = Harness::with(|config| config.registration_open = false);
    let (status, body) = closed
        .json(
            "POST",
            "/v1/accounts",
            None,
            Some(Person::new("a@b.co").register_body()),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("registration_closed"))
    );
    let invited = Harness::with(|config| config.invite_code = Some("open-sesame".into()));
    let mut body = Person::new("a@b.co").register_body();
    assert_eq!(
        invited
            .json("POST", "/v1/accounts", None, Some(body.clone()))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    body["invite"] = json!("open-sesame");
    assert_eq!(
        invited
            .json("POST", "/v1/accounts", None, Some(body))
            .await
            .0,
        StatusCode::CREATED
    );
}

