#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::{
        Router,
        http::{HeaderMap, StatusCode, header},
        routing::get,
    };
    use serde_json::{json, to_value};
    use talksify_lib::provider::{AssistantProvider, ModelProvider, ProviderSettings};
    use tokio::{net::TcpListener, sync::watch, time::sleep};

    fn local(base_url: String) -> impl ModelProvider {
        ProviderSettings {
            provider: AssistantProvider::Local,
            base_url: Some(base_url),
            ..ProviderSettings::default()
        }
        .configure("talksify.test.models")
    }

    #[tokio::test]
    async fn anonymous_discovery_recovers_from_a_private_server_error_before_model_selection() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let provider = local(format!("http://{}/v1", listener.local_addr().unwrap()));
        assert_eq!(provider.agent().err().as_deref(), Some("Enter a model ID."));

        let (reply, response) = watch::channel((
            StatusCode::BAD_REQUEST,
            r#"{"error":{"message":"private server details"}}"#,
        ));
        let app = Router::new().route(
            "/v1/models",
            get(move |headers: HeaderMap| async move {
                let (status, body) = if headers.contains_key(header::AUTHORIZATION) {
                    (StatusCode::FORBIDDEN, "")
                } else {
                    *response.borrow()
                };
                (status, [(header::CONTENT_TYPE, "application/json")], body)
            }),
        );
        let catalog = tokio::select! {
            _ = sleep(Duration::from_secs(5)) => panic!("model discovery timed out"),
            _ = axum::serve(listener, app) => panic!("model server stopped"),
            result = async {
                assert_eq!(
                    provider.models().await.err().as_deref(),
                    Some("Could not load models from this endpoint.")
                );
                reply.send((
                    StatusCode::OK,
                    r#"{"data":[{"id":"plain"},{"id":"named","name":"Local Model"}]}"#,
                )).unwrap();
                provider.models().await
            } => result.unwrap(),
        };
        assert_eq!(
            to_value(catalog).unwrap(),
            json!({
                "account_id": null,
                "email": null,
                "models": [
                    {"slug": "plain", "display_name": null},
                    {"slug": "named", "display_name": "Local Model"}
                ]
            })
        );
    }

    #[tokio::test]
    async fn invalid_endpoint_reports_a_settings_error_without_connecting() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let provider = local(format!("ftp://{}/v1", listener.local_addr().unwrap()));
        let result = tokio::select! {
            _ = sleep(Duration::from_secs(5)) => panic!("endpoint validation timed out"),
            _ = listener.accept() => panic!("connected to an invalid endpoint"),
            result = provider.models() => result,
        };
        assert_eq!(
            result.err().as_deref(),
            Some("Enter an HTTP or HTTPS endpoint.")
        );
    }
}
