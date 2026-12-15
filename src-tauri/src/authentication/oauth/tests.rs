#[cfg(test)]
mod open_id {
    use std::collections::HashMap;
    use std::net::Ipv4Addr;
    use std::sync::{Arc, LazyLock, Mutex};

    use axum::Router;
    use axum::body::Bytes;
    use axum::http::{Uri, header};
    use axum::response::{IntoResponse, Response};
    use axum::routing::{get, post};
    use chrono::Utc;
    use openidconnect::core::{
        CoreIdToken, CoreIdTokenClaims, CoreJwsSigningAlgorithm, CoreRsaPrivateSigningKey,
    };
    use openidconnect::{
        Audience, EmptyAdditionalClaims, EndUserEmail, PkceCodeChallenge, PkceCodeVerifier,
        PrivateSigningKey, StandardClaims, SubjectIdentifier,
    };
    use rsa::RsaPrivateKey;
    use rsa::pkcs1::EncodeRsaPrivateKey;
    use rsa::pkcs8::LineEnding;
    use rsa::rand_core::OsRng;
    use serde_json::{Value, json};
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;
    use url::form_urlencoded;

    use super::super::*;

    static KEY: LazyLock<CoreRsaPrivateSigningKey> = LazyLock::new(|| {
        let key = RsaPrivateKey::new(&mut OsRng, 2048).unwrap();
        let pem = key.to_pkcs1_pem(LineEnding::LF).unwrap();
        CoreRsaPrivateSigningKey::from_pem(&pem, None).unwrap()
    });

    type Params = HashMap<String, String>;

    #[derive(Clone)]
    struct Loopback(reqwest::Client);

    impl<'a> AsyncHttpClient<'a> for Loopback {
        type Error = <reqwest::Client as AsyncHttpClient<'a>>::Error;
        type Future = <reqwest::Client as AsyncHttpClient<'a>>::Future;

        fn call(&'a self, mut request: HttpRequest) -> Self::Future {
            assert_eq!(request.uri().host(), Some("127.0.0.1"));
            let mut parts = request.uri().clone().into_parts();
            parts.scheme = Some(axum::http::uri::Scheme::HTTP);
            *request.uri_mut() = Uri::from_parts(parts).unwrap();
            self.0.call(request)
        }
    }

    struct Issuer<'a> {
        client_id: &'static str,
        config: &'a OAuthConfig,
        url: IssuerUrl,
        http: reqwest::Client,
        provider: Provider<'a, Loopback>,
        reply: Arc<Mutex<Option<Response>>>,
        posts: mpsc::UnboundedReceiver<(String, Params)>,
    }

    fn json_response(body: Value) -> Response {
        (
            [(header::CONTENT_TYPE, "application/json")],
            body.to_string(),
        )
            .into_response()
    }

    async fn with_issuer(test: impl for<'a> AsyncFnOnce(Issuer<'a>)) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let base = format!("https://{}", listener.local_addr().unwrap());
        let metadata = json!({
            "issuer": base,
            "authorization_endpoint": format!("{base}/authorize"),
            "token_endpoint": format!("{base}/token"),
            "revocation_endpoint": format!("{base}/revoke"),
            "jwks_uri": format!("{base}/keys"),
            "response_types_supported": ["code"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["RS256"]
        });
        let keys = json!({"keys": [KEY.as_verification_key()]});
        let (sender, posts) = mpsc::unbounded_channel();
        let reply = Arc::new(Mutex::new(None));
        let pending = Arc::clone(&reply);
        let endpoint = post(move |uri: Uri, body: Bytes| async move {
            let form = form_urlencoded::parse(&body).into_owned().collect();
            sender.send((uri.path().to_owned(), form)).unwrap();
            pending
                .lock()
                .unwrap()
                .take()
                .expect("unexpected issuer request")
        });
        let app = Router::new()
            .route(
                "/.well-known/openid-configuration",
                get(move || async move { json_response(metadata) }),
            )
            .route("/keys", get(move || async move { json_response(keys) }))
            .route("/token", endpoint.clone())
            .route("/revoke", endpoint);
        let url = IssuerUrl::new(base.clone()).unwrap();
        let config = OAuthConfig {
            protocol: Protocol::OpenId { issuer: base },
            ..crate::authentication::fixtures::test_config()
        };
        let http = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let issuer = Issuer {
            client_id: "issued-client",
            config: &config,
            url,
            provider: Provider::new(&config, Loopback(http.clone())).unwrap(),
            http,
            reply,
            posts,
        };
        tokio::select! {
            _ = axum::serve(listener, app) => panic!("issuer stopped"),
            result = tokio::time::timeout(Duration::from_secs(5), test(issuer)) => result.unwrap(),
        }
    }

    #[derive(Clone, Copy, Debug)]
    enum Login {
        Granted,
        NoPlan,
        WrongNonce,
        WrongParty,
        SwappedAccessToken,
        SwappedClient,
    }

    impl Issuer<'_> {
        fn respond(&self, status: StatusCode, body: Value) {
            *self.reply.lock().unwrap() = Some((status, json_response(body)).into_response());
        }

        fn posted(&mut self, path: &str) -> Params {
            let (endpoint, form) = self.posts.try_recv().unwrap();
            assert_eq!(endpoint, path);
            assert_eq!(form["client_id"], self.client_id);
            form
        }

        fn identity(&self, nonce: &str, party: &str, subject: &str) -> CoreIdToken {
            let now = Utc::now();
            let claims = CoreIdTokenClaims::new(
                self.url.clone(),
                vec![Audience::new(self.client_id.into())],
                now + chrono::Duration::minutes(5),
                now,
                StandardClaims::new(SubjectIdentifier::new(subject.into()))
                    .set_email(Some(EndUserEmail::new("user@example.test".into()))),
                EmptyAdditionalClaims {},
            )
            .set_nonce(Some(Nonce::new(nonce.into())))
            .set_authorized_party(Some(ClientId::new(party.into())));
            CoreIdToken::new(
                claims,
                &*KEY,
                CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
                Some(&AccessToken::new("access".into())),
                None,
            )
            .unwrap()
        }

        async fn login(
            &mut self,
            mode: Login,
            saved: Option<&Registration>,
        ) -> Result<Registration, String> {
            let (open, mut browser) = mpsc::unbounded_channel();
            let login = self.provider.sign_in("test-host", saved, move |url| {
                open.send(Url::parse(url).unwrap()).unwrap();
                Ok(())
            });
            let callback = async {
                let url = browser.recv().await.unwrap();
                let query: Params = url.query_pairs().into_owned().collect();
                let redirect = Url::parse(&query["redirect_uri"]).unwrap();
                assert_eq!(redirect.host_str(), Some("127.0.0.1"));
                if matches!(mode, Login::Granted) {
                    let stray = self
                        .http
                        .get(redirect.clone())
                        .query(&[("state", "wrong"), ("error", "access_denied")])
                        .send()
                        .await
                        .unwrap();
                    assert_eq!(stray.status(), StatusCode::BAD_REQUEST);
                }
                let nonce = if matches!(mode, Login::WrongNonce) {
                    "stale"
                } else {
                    &query["nonce"]
                };
                let party = if matches!(mode, Login::WrongParty) {
                    "other-client"
                } else {
                    self.client_id
                };
                let access = if matches!(mode, Login::SwappedAccessToken) {
                    "swapped"
                } else {
                    "access"
                };
                let scope = if matches!(mode, Login::NoPlan) {
                    let denied = self.config.required_scopes[0];
                    query["scope"]
                        .split_whitespace()
                        .filter(|scope| *scope != denied)
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    query["scope"].clone()
                };
                self.respond(
                    StatusCode::OK,
                    json!({
                        "id_token": self.identity(nonce, party, "user-1"),
                        "access_token": access,
                        "refresh_token": "original",
                        "token_type": "Bearer",
                        "expires_in": 3600,
                        "scope": scope
                    }),
                );
                let client = if matches!(mode, Login::SwappedClient) {
                    "other-client"
                } else {
                    self.client_id
                };
                self.http
                    .get(redirect)
                    .query(&[
                        ("state", query["state"].as_str()),
                        ("code", "grant"),
                        ("client_id", client),
                    ])
                    .send()
                    .await
                    .unwrap()
                    .error_for_status()
                    .unwrap();
                query
            };
            let (result, query) = tokio::join!(login, callback);
            if matches!(mode, Login::SwappedClient) {
                assert_eq!(query["client_id"], self.client_id);
                assert_eq!(query["prompt"], "consent");
                assert!(
                    self.posts.is_empty(),
                    "the substituted grant must not be redeemed"
                );
            } else {
                let form = self.posted("/token");
                assert_eq!(form["code"], "grant");
                assert_eq!(form["redirect_uri"], query["redirect_uri"]);
                let verifier = PkceCodeVerifier::new(form["code_verifier"].clone());
                assert_eq!(
                    PkceCodeChallenge::from_code_verifier_sha256(&verifier).as_str(),
                    query["code_challenge"]
                );
            }
            result
        }
    }

    #[tokio::test]
    async fn stray_callback_does_not_consume_sign_in_and_rotated_credentials_can_be_revoked() {
        with_issuer(async |mut issuer| {
            let mut account = issuer.login(Login::Granted, None).await.unwrap();
            assert_eq!(account.client_id, issuer.client_id);
            assert_eq!(account.subject, "user-1");
            assert_eq!(account.email.as_deref(), Some("user@example.test"));
            assert!(issuer.config.enabled(account.tokens.as_ref().unwrap()));

            issuer.respond(
                StatusCode::OK,
                json!({
                    "access_token": "renewed",
                    "refresh_token": "rotated",
                    "token_type": "Bearer",
                    "expires_in": 3600
                }),
            );
            let renewed = issuer.provider.refresh(&account).await.unwrap();
            assert_eq!(issuer.posted("/token")["refresh_token"], "original");
            assert_eq!(renewed.access_token, "renewed");
            assert!(issuer.config.enabled(&renewed));
            assert_eq!(renewed.id_token, account.tokens.as_ref().unwrap().id_token);
            account.tokens = Some(renewed);
            issuer.respond(StatusCode::OK, json!({}));
            issuer.provider.revoke(&account).await.unwrap();
            assert_eq!(issuer.posted("/revoke")["token"], "rotated");
        })
        .await;
    }

    #[tokio::test]
    async fn signed_identity_must_match_the_login_and_access_token() {
        with_issuer(async |mut issuer| {
            for mode in [
                Login::WrongNonce,
                Login::WrongParty,
                Login::SwappedAccessToken,
            ] {
                assert!(issuer.login(mode, None).await.is_err(), "accepted {mode:?}");
            }
        })
        .await;
    }

    #[tokio::test]
    async fn partial_consent_does_not_enable_the_plan_or_allow_a_different_client_on_reconnect() {
        with_issuer(async |mut issuer| {
            let account = issuer.login(Login::NoPlan, None).await.unwrap();
            assert!(!issuer.config.enabled(account.tokens.as_ref().unwrap()));
            assert!(
                issuer
                    .login(Login::SwappedClient, Some(&account))
                    .await
                    .is_err()
            );
        })
        .await;
    }

    #[tokio::test]
    async fn only_terminal_refresh_failures_require_signing_in_again() {
        with_issuer(async |mut issuer| {
            let account = issuer.login(Login::Granted, None).await.unwrap();
            issuer.respond(
                StatusCode::SERVICE_UNAVAILABLE,
                json!({"error": "invalid_grant"}),
            );
            assert!(matches!(
                issuer.provider.refresh(&account).await,
                Err(RefreshError::Temporary(_))
            ));

            let nonce = account.tokens.as_ref().unwrap().nonce.secret();
            issuer.respond(
                StatusCode::OK,
                json!({
                    "id_token": issuer.identity(nonce, issuer.client_id, "different-user"),
                    "access_token": "access",
                    "token_type": "Bearer",
                    "expires_in": 3600,
                    "refresh_token": "different-refresh"
                }),
            );
            assert!(matches!(
                issuer.provider.refresh(&account).await,
                Err(RefreshError::Temporary(_))
            ));

            for body in [
                json!({"error": "invalid_grant"}),
                json!({"error": {"code": "refresh_token_reused"}}),
            ] {
                issuer.respond(StatusCode::BAD_REQUEST, body);
                assert!(matches!(
                    issuer.provider.refresh(&account).await,
                    Err(RefreshError::Expired)
                ));
            }
        })
        .await;
    }
}
