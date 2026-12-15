use std::{
    collections::VecDeque,
    convert::Infallible,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    body::Bytes,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response, Sse, sse::Event},
    routing::post,
};
use futures::{StreamExt, stream};
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::Notify, task::JoinHandle};

pub(crate) struct MockReply {
    pub(crate) authorization: Option<&'static str>,
    output: Value,
    gate: Option<Arc<Notify>>,
    pub(crate) finish: Option<Arc<Notify>>,
}

impl MockReply {
    pub(crate) fn new(output: Value) -> Self {
        Self {
            authorization: None,
            output,
            gate: None,
            finish: None,
        }
    }

    pub(crate) fn message(text: String, gate: Option<Arc<Notify>>) -> Self {
        Self {
            gate,
            ..Self::new(json!({
                "type": "message",
                "role": "assistant",
                "status": "completed",
                "content": [{ "type": "output_text", "text": text, "annotations": [] }]
            }))
        }
    }

    async fn respond(mut self, index: usize, stream: bool) -> Response {
        if let Some(gate) = self.gate {
            gate.notified().await;
        }
        let output = &mut self.output;
        if output["type"] == "function_call" && output["call_id"].is_null() {
            output["call_id"] = json!(format!("call_{index}"));
        }
        if output["id"].is_null() {
            let prefix = if output["type"] == "function_call" {
                "fc"
            } else {
                "msg"
            };
            output["id"] = json!(format!("{prefix}_{index}"));
        }
        let delta = self.finish.as_ref().map(|_| {
            let event = json!({
                "type": "response.output_text.delta",
                "sequence_number": 1,
                "item_id": output["id"],
                "output_index": 0,
                "content_index": 0,
                "delta": output["content"][0]["text"]
            });
            Event::default().data(event.to_string())
        });
        let response = json!({
            "id": format!("resp_{index}"),
            "object": "response",
            "status": "completed",
            "model": "test-model",
            "output": [self.output]
        });
        if !stream {
            return (
                [(header::CONTENT_TYPE, "application/json")],
                response.to_string(),
            )
                .into_response();
        }
        let completed = stream::once(async move {
            if let Some(finish) = self.finish {
                finish.notified().await;
            }
            let event = json!({
                "type": "response.completed",
                "response": response
            });
            Event::default().data(event.to_string())
        });
        let events = stream::iter(delta)
            .chain(completed)
            .chain(stream::iter([Event::default().data("[DONE]")]))
            .map(Ok::<_, Infallible>);
        Sse::new(events).into_response()
    }
}

pub(crate) async fn spawn_mock_server(
    authorization: Option<&'static str>,
    replies: Vec<MockReply>,
) -> std::io::Result<(String, Arc<Mutex<Vec<Value>>>, JoinHandle<()>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base_url = format!("http://{}", listener.local_addr()?);
    let queue = Arc::new(Mutex::new(VecDeque::from(replies)));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&requests);
    let respond = move |headers: HeaderMap, body: Bytes| async move {
        let Ok(request) = serde_json::from_slice::<Value>(&body) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let stream = request["stream"] == true;
        let (index, reply) = {
            let (Ok(mut queue), Ok(mut recorded)) = (queue.lock(), recorded.lock()) else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            recorded.push(request);
            let expected = queue
                .front()
                .and_then(|r| r.authorization)
                .or(authorization);
            if !headers
                .get_all(header::AUTHORIZATION)
                .iter()
                .map(|value| value.as_bytes())
                .eq(expected.map(str::as_bytes))
            {
                return StatusCode::FORBIDDEN.into_response();
            }
            let Some(reply) = queue.pop_front() else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            (recorded.len(), reply)
        };
        reply.respond(index, stream).await
    };
    let app = Router::new().route("/responses", post(respond));
    let server = tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            eprintln!("mock server failed: {error}");
        }
    });
    Ok((base_url, requests, server))
}
