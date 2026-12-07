//! The admin area: it needs the token, failed guesses are limited, and without a token there is none.

use super::*;

#[tokio::test]
async fn the_admin_area_needs_the_token_and_failed_guesses_are_limited() {
    let app = start().await;
    let addr = app.addr;
    let none = send(addr, "GET", "/admin/reports", &[], b"").await;
    assert_eq!(none.status, 401);
    let challenge = none.header("www-authenticate").unwrap();
    assert!(challenge.contains("Basic realm=\"sid-crash\"") && challenge.contains("Bearer"));
    for path in [
        "/admin",
        "/admin/",
        "/admin/groups",
        "/admin/stats",
        "/admin/reports/0123456789abcdef",
    ] {
        assert_eq!(
            send(addr, "GET", path, &[], b"").await.status,
            401,
            "{path}"
        );
    }
    let (_, good) = bearer();
    let delete_without = send(addr, "DELETE", "/admin/reports/0123456789abcdef", &[], b"").await;
    assert_eq!(delete_without.status, 401);

    let wrong = send(
        addr,
        "GET",
        "/admin/reports",
        &[("Authorization", "Bearer wrong")],
        b"",
    )
    .await;
    assert_eq!(wrong.status, 401);
    let almost = send(
        addr,
        "GET",
        "/admin/reports",
        &[("Authorization", &format!("{good}x"))],
        b"",
    )
    .await;
    assert_eq!(almost.status, 401);
    let basic = format!("Basic {}", STANDARD.encode(format!("anyone:{ADMIN}")));
    let by_basic = send(
        addr,
        "GET",
        "/admin/reports",
        &[("Authorization", &basic)],
        b"",
    )
    .await;
    assert_eq!(by_basic.status, 200);
    let bad_basic = format!("Basic {}", STANDARD.encode("anyone:wrong"));
    assert_eq!(
        send(
            addr,
            "GET",
            "/admin/reports",
            &[("Authorization", &bad_basic)],
            b""
        )
        .await
        .status,
        401
    );

    // Guessing is slowed down, and the right token is never locked out.
    let mut limited = false;
    for _ in 0..30 {
        let reply = send(
            addr,
            "GET",
            "/admin/reports",
            &[("Authorization", "Bearer guess")],
            b"",
        )
        .await;
        limited |= reply.status == 429;
    }
    assert!(limited, "failed guesses end up answered with 429");
    assert_eq!(admin_get(addr, "/admin/reports").await.status, 200);

    // Upload keys do not open the admin, and the admin token is no upload key.
    let key_as_admin = send(
        addr,
        "GET",
        "/admin/reports",
        &[("Authorization", &format!("Bearer {KEY}"))],
        b"",
    )
    .await;
    assert_ne!(key_as_admin.status, 200);
    assert_eq!(upload(addr, &windows_dump(0), ADMIN).await.status, 401);
    app.stop().await;
}

#[tokio::test]
async fn without_an_admin_token_there_is_no_admin_area() {
    let app = start_with(|config| config.admin_token = None).await;
    for path in ["/admin", "/admin/reports", "/admin/groups", "/admin/stats"] {
        let reply = admin_get(app.addr, path).await;
        assert_eq!(reply.status, 404, "{path}");
    }
    // Uploads still work.
    assert_eq!(upload(app.addr, &windows_dump(0), KEY).await.status, 200);
    app.stop().await;
}
