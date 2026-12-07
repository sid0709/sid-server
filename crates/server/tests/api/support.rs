use super::*;

pub(super) struct Harness {
    pub(super) state: AppState,
    pub(super) app: Router,
    pub(super) mailer: Arc<MemoryMailer>,
}

impl Harness {
    pub(super) fn new() -> Self {
        Self::with(|_| {})
    }

    pub(super) fn with(adjust: impl FnOnce(&mut Config)) -> Self {
        let mut config = Config::for_tests();
        adjust(&mut config);
        let mailer = Arc::new(MemoryMailer::default());
        let state = build_state_with(config, mailer.clone(), Arc::new(NoPush)).unwrap();
        Self {
            app: app(state.clone()),
            state,
            mailer,
        }
    }

    pub(super) async fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value, HeaderMap) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let body = match body {
            Some(body) => {
                request = request.header("content-type", "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = self
            .app
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        let bytes = axum::body::to_bytes(body, 64 * 1024 * 1024).await.unwrap();
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (parts.status, value, parts.headers)
    }

    pub(super) async fn json(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, value, _) = self.call(method, path, token, body).await;
        (status, value)
    }

    /// Registers an account with random keys; the keys are what a client would have derived.
    pub(super) async fn register(&self, email: &str) -> Signed {
        let person = Person::new(email);
        let (status, answer) = self
            .json("POST", "/v1/accounts", None, Some(person.register_body()))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        person.signed_in(&answer)
    }

    pub(super) async fn login(&self, person: &Person, device: &Kit) -> (StatusCode, Value) {
        self.json(
            "POST",
            "/v1/sessions",
            None,
            Some(person.login_body(device)),
        )
        .await
    }
}

#[derive(Clone)]
pub(super) struct Kit {
    pub(super) id: String,
    pub(super) public_key: String,
}

impl Kit {
    pub(super) fn new() -> Self {
        Self {
            id: random_id(),
            public_key: encode(random_bytes::<32>()),
        }
    }

    pub(super) fn body(&self, name: &str) -> Value {
        json!({ "id": self.id, "name": name, "platform": "macos", "public_key": self.public_key })
    }
}

#[derive(Clone)]
pub(super) struct Person {
    pub(super) email: String,
    pub(super) auth_key: String,
    pub(super) wrapped_ak: String,
    pub(super) recovery_auth: String,
    pub(super) recovery_wrapped: String,
    pub(super) kit: Kit,
}

pub(super) struct Signed {
    pub(super) person: Person,
    pub(super) account_id: String,
    pub(super) access: String,
    pub(super) refresh: String,
}

impl Person {
    pub(super) fn new(email: &str) -> Self {
        Self {
            email: email.to_owned(),
            auth_key: encode(random_bytes::<32>()),
            wrapped_ak: encode(random_bytes::<73>()),
            recovery_auth: encode(random_bytes::<32>()),
            recovery_wrapped: encode(random_bytes::<73>()),
            kit: Kit::new(),
        }
    }

    pub(super) fn register_body(&self) -> Value {
        json!({
            "email": self.email,
            "auth_key": self.auth_key,
            "kdf": { "alg": "argon2id", "m": 65536, "t": 3, "p": 1 },
            "wrapped_ak": self.wrapped_ak,
            "recovery": { "auth": self.recovery_auth, "wrapped_ak": self.recovery_wrapped },
            "device": self.kit.body("First"),
        })
    }

    pub(super) fn login_body(&self, device: &Kit) -> Value {
        json!({ "email": self.email, "auth_key": self.auth_key, "device": device.body("Second") })
    }

    pub(super) fn signed_in(&self, answer: &Value) -> Signed {
        Signed {
            person: self.clone(),
            account_id: answer["account_id"].as_str().unwrap().to_owned(),
            access: answer["session"]["access_token"]
                .as_str()
                .unwrap()
                .to_owned(),
            refresh: answer["session"]["refresh_token"]
                .as_str()
                .unwrap()
                .to_owned(),
        }
    }
}

pub(super) fn record(id: &str, updated_at: u64, fill: u8) -> Value {
    json!({ "id": id, "updated_at": updated_at, "schema": 1, "payload": encode(vec![fill; 60]) })
}

pub(super) fn now_millis(h: &Harness) -> u64 {
    h.state.clock.now_millis()
}

