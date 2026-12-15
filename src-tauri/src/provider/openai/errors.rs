use std::error::Error;

pub(super) fn identifier(value: &str, token: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && !value.contains(token)
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.[]".contains(&c))
}

pub(super) fn log(
    stage: &str,
    cause: &str,
    status: Option<u16>,
    code: Option<&str>,
    request_id: Option<&str>,
) {
    log::error!(
        "OpenAI stage={stage} cause={cause} status={} code={} request_id={}",
        status
            .map(|value| value.to_string())
            .as_deref()
            .unwrap_or("-"),
        code.unwrap_or("-"),
        request_id.unwrap_or("-"),
    );
}

pub(super) fn network(
    error: &(dyn Error + 'static),
    received: bool,
) -> (&'static str, &'static str) {
    let mut connecting = false;
    let mut reason = None;
    for cause in std::iter::successors(Some(error), |&err| err.source()) {
        if let Some(err) = cause.downcast_ref::<rig::rig_reqwest::reqwest::Error>() {
            if err.is_timeout() {
                return ("timeout", "The OpenAI request timed out. Try again.");
            }
            if err.is_builder() {
                return ("request_build", "Couldn’t build the OpenAI request.");
            }
            connecting |= err.is_connect();
        }
        if let Some(err) = cause.downcast_ref::<std::io::Error>() {
            use std::io::ErrorKind;
            reason = Some(match err.kind() {
                ErrorKind::TimedOut => {
                    return ("timeout", "The OpenAI request timed out. Try again.");
                }
                ErrorKind::ConnectionRefused => "connection_refused",
                ErrorKind::ConnectionReset => "connection_reset",
                ErrorKind::ConnectionAborted => "connection_aborted",
                ErrorKind::BrokenPipe => "broken_pipe",
                ErrorKind::UnexpectedEof => "unexpected_eof",
                ErrorKind::NetworkUnreachable => "network_unreachable",
                ErrorKind::HostUnreachable => "host_unreachable",
                _ => continue,
            });
        }
    }
    if received {
        (
            reason.unwrap_or("stream_read"),
            "The OpenAI response stream was interrupted. Try again.",
        )
    } else if connecting || reason.is_some() {
        (
            reason.unwrap_or("connect"),
            "Couldn’t connect to OpenAI. Check your connection and try again.",
        )
    } else {
        (
            "request_send",
            "The OpenAI request failed before a response arrived. Try again.",
        )
    }
}

pub(super) fn disconnected(code: &str) -> bool {
    matches!(
        code,
        "access_token_revoked"
            | "token_revoked"
            | "authorization_revoked"
            | "session_revoked"
            | "refresh_token_invalidated"
            | "refresh_token_reused"
    )
}

pub(super) fn message(status: u16, code: &str) -> &'static str {
    match code {
        code if disconnected(code) => "ChatGPT was disconnected. Sign in again in Settings.",
        "subscription_sharing_usage_limit_exceeded" => {
            "ChatGPT plan usage limit reached. Select Manage usage to check your limits."
        }
        "subscription_sharing_user_not_eligible" => {
            "ChatGPT plan usage is unavailable for this account or workspace."
        }
        "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" => {
            "OpenAI couldn’t check your ChatGPT plan. Try again later."
        }
        "subscription_sharing_unsupported_capability" => {
            "This model or feature isn’t supported by ChatGPT plan usage."
        }
        "subscription_sharing_route_not_supported" => {
            "This OpenAI endpoint doesn’t support ChatGPT plan usage."
        }
        "chatpass_v2_scope_not_authorized" | "chatpass_v2_invalid_authorization_context" => {
            "Check ChatGPT plan permissions for this account in Settings."
        }
        "subscription_sharing_invalid_user" => {
            "OpenAI couldn’t verify the selected ChatGPT account. Check the account in Settings."
        }
        "model_not_found" => "Choose an available OpenAI model in Settings.",
        _ => match status {
            401 => {
                "OpenAI didn’t accept this account. Check your ChatGPT sign-in and plan permissions."
            }
            403 => {
                "OpenAI restricted this request. Check account, workspace and region permissions."
            }
            429 => "OpenAI is limiting requests. Check your usage or try again later.",
            500..=599 => "OpenAI is temporarily unavailable. Try again later.",
            _ => "OpenAI couldn’t complete the request. Check your model and ChatGPT plan access.",
        },
    }
}
