//! Changing the password and the recovery key.

use super::*;

#[tokio::test]
async fn changing_the_password_signs_the_other_devices_out() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let kit = Kit::new();
    let (_, answer) = h.login(&first.person, &kit).await;
    let second = first.person.signed_in(&answer);
    let new_auth = encode(random_bytes::<32>());
    let new_wrapped = encode(random_bytes::<73>());
    let change = json!({
        "auth_key": first.person.auth_key, "new_auth_key": new_auth,
        "kdf": { "alg": "argon2id", "m": 32768, "t": 3, "p": 1 }, "wrapped_ak": new_wrapped,
    });
    // The old password is checked first.
    let mut wrong = change.clone();
    wrong["auth_key"] = json!(encode(random_bytes::<32>()));
    let (status, body) = h
        .json(
            "POST",
            "/v1/account/password",
            Some(&first.access),
            Some(wrong),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("invalid_credentials"))
    );
    let (status, _) = h
        .json(
            "POST",
            "/v1/account/password",
            Some(&first.access),
            Some(change),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // The other device is out; this one stays; the new password and wrap and parameters are in force.
    assert_eq!(
        h.json("GET", "/v1/account", Some(&second.access), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.json("GET", "/v1/account", Some(&first.access), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        h.login(&first.person, &Kit::new()).await.0,
        StatusCode::UNAUTHORIZED
    );
    let mut changed = first.person.clone();
    changed.auth_key = new_auth;
    let (status, answer) = h.login(&changed, &Kit::new()).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["wrapped_ak"], new_wrapped);
    assert_eq!(answer["kdf"]["m"], 32768);
    // Too weak parameters are refused.
    let weak = json!({ "auth_key": changed.auth_key, "new_auth_key": encode(random_bytes::<32>()),
        "kdf": { "alg": "argon2id", "m": 1024, "t": 1, "p": 1 }, "wrapped_ak": encode(random_bytes::<73>()) });
    let token = answer["session"]["access_token"].as_str().unwrap();
    let (status, body) = h
        .json("POST", "/v1/account/password", Some(token), Some(weak))
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("bad_kdf"))
    );
}

#[tokio::test]
async fn the_recovery_key_sets_a_new_password_and_removes_every_old_session() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let begin = json!({ "email": "kim@example.com", "recovery_auth": first.person.recovery_auth });
    // A wrong recovery key and an unknown email are the same answer.
    let wrong =
        json!({ "email": "kim@example.com", "recovery_auth": encode(random_bytes::<32>()) });
    let (s1, b1) = h
        .json("POST", "/v1/recovery/begin", None, Some(wrong))
        .await;
    let unknown =
        json!({ "email": "nobody@example.com", "recovery_auth": encode(random_bytes::<32>()) });
    let (s2, b2) = h
        .json("POST", "/v1/recovery/begin", None, Some(unknown))
        .await;
    assert_eq!(
        (s1, s2),
        (StatusCode::UNAUTHORIZED, StatusCode::UNAUTHORIZED)
    );
    assert_eq!(b1, b2);
    let (status, started) = h
        .json("POST", "/v1/recovery/begin", None, Some(begin))
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["wrapped_ak"], first.person.recovery_wrapped);
    let session = started["recovery_session"].as_str().unwrap().to_owned();
    let new_auth = encode(random_bytes::<32>());
    let new_wrapped = encode(random_bytes::<73>());
    let new_kit = Kit::new();
    let complete = json!({
        "recovery_session": session, "new_auth_key": new_auth,
        "kdf": { "alg": "argon2id", "m": 65536, "t": 3, "p": 1 }, "wrapped_ak": new_wrapped,
        "device": new_kit.body("After recovery"),
    });
    let (status, done) = h
        .json(
            "POST",
            "/v1/recovery/complete",
            None,
            Some(complete.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["wrapped_ak"], new_wrapped);
    // The old device and the old password are gone; the recovery session works once.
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
    let new_token = done["session"]["access_token"].as_str().unwrap();
    let (_, account) = h.json("GET", "/v1/account", Some(new_token), None).await;
    assert_eq!(account["devices"], 1);
    let (status, _) = h
        .json("POST", "/v1/recovery/complete", None, Some(complete))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // The recovery key still works afterwards, and can be replaced.
    let rotate = json!({ "auth_key": new_auth, "recovery": { "auth": encode(random_bytes::<32>()), "wrapped_ak": encode(random_bytes::<73>()) } });
    let (status, _) = h
        .json(
            "POST",
            "/v1/account/recovery-key",
            Some(new_token),
            Some(rotate),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = h
        .json(
            "POST",
            "/v1/recovery/begin",
            None,
            Some(
                json!({ "email": "kim@example.com", "recovery_auth": first.person.recovery_auth }),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

