#[cfg(test)]
mod tests {
    use std::{collections::HashMap, net::Ipv4Addr, time::Duration};

    use axum::{
        Router,
        body::Bytes,
        extract::Query,
        http::header,
        response::{IntoResponse, Redirect},
        routing::{get, post},
    };
    use openidconnect::reqwest;
    use serde_json::{json, to_value};
    use tokio::{net::TcpListener, sync::mpsc, time::timeout};
    use url::{Url, form_urlencoded};

    use crate::authentication::{
        AccountManagement, Accounts, Authenticate, OAuth, OAuthConfig, Protocol, SignIn,
        fixtures::TestKeychain,
    };

    type Params = HashMap<String, String>;

    async fn authorize(Query(query): Query<Params>) -> Redirect {
        assert_eq!(query["client_id"], "desktop");
        assert_eq!(query["scope"], "files.read");
        assert!(!query.contains_key("host_id"));
        assert!(!query.keys().any(|key| key.ends_with("_hint")));
        let mut callback = Url::parse(&query["redirect_uri"]).unwrap();
        assert_eq!(callback.host_str(), Some("127.0.0.1"));
        callback
            .query_pairs_mut()
            .append_pair("state", &query["state"])
            .append_pair("code", "grant");
        Redirect::temporary(callback.as_str())
    }

    async fn token(body: Bytes) -> impl IntoResponse {
        let form: Params = form_urlencoded::parse(&body).into_owned().collect();
        assert_eq!(form["client_id"], "desktop");
        assert_eq!(form["code"], "grant");
        let response = json!({
            "access_token": "private-access",
            "refresh_token": "private-refresh",
            "token_type": "Bearer",
            "expires_in": 3600,
            "email": "unverified@example.test",
            "sub": "private-user"
        });
        (
            [(header::CONTENT_TYPE, "application/json")],
            response.to_string(),
        )
    }

    async fn sign_in(connection: &OAuth) -> Accounts {
        let attempt = SignIn::default();
        let (open, mut browser) = mpsc::unbounded_channel();
        let login = connection.sign_in(&attempt, None, move |url| {
            open.send(Url::parse(url).unwrap()).unwrap();
            Ok(())
        });
        let visit = async {
            let url = browser.recv().await.unwrap();
            assert_eq!(url.host_str(), Some("127.0.0.1"));
            let http = reqwest::Client::builder().no_proxy().build().unwrap();
            http.get(url)
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();
        };
        let (status, ()) = tokio::join!(login, visit);
        status.unwrap()
    }

    fn assert_status(status: Accounts, welcome: bool) {
        assert_eq!(
            to_value(status).unwrap(),
            json!({
                "accounts": [{
                    "id": "desktop", "email": null, "signed_in": true, "plan_enabled": true
                }],
                "active": "desktop", "welcome": welcome, "warning": null
            })
        );
    }

    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn fixed_client_grant_without_identity_or_scope_survives_cancelled_reconnect() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let issuer = Router::new()
            .route("/authorize", get(authorize))
            .route("/token", post(token));
        let keychain = TestKeychain::new(OAuthConfig {
            name: "Files",
            protocol: Protocol::OAuth {
                authorization_url: format!("{base}/authorize"),
                token_url: format!("{base}/token"),
                revocation_url: None,
            },
            client_id: "desktop",
            callback_path: "/callback",
            scopes: &["files.read"],
            required_scopes: &["files.read"],
            resource: None,
            registration: None,
        });
        let connection = keychain.connection();
        let status = tokio::select! {
            _ = axum::serve(listener, issuer) => panic!("issuer stopped"),
            result = timeout(Duration::from_secs(5), sign_in(&connection)) => result.unwrap(),
        };
        assert_status(status, true);
        let access = connection.authorize(None).await.unwrap();
        assert_eq!(access.account_id, "desktop");
        assert_eq!(access.email, None);
        assert_eq!(access.token.expose(), "private-access");

        let attempt = SignIn::default();
        let reconnect = connection.sign_in(&attempt, Some(access.account_id), |_| {
            attempt.cancel();
            Ok(())
        });
        let cancelled = timeout(Duration::from_secs(5), reconnect)
            .await
            .unwrap()
            .unwrap();
        assert_status(cancelled, false);

        let reopened = keychain.connection();
        assert_status(reopened.accounts(None).await.unwrap(), false);
        let restored = reopened.authorize(None).await.unwrap();
        assert_eq!(restored.token.expose(), "private-access");
    }
}
