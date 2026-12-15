use std::{fmt::Write, sync::Arc};

use a2ui_core::{error::A2uiError, validation::validate_agent_message_v10};
use a2ui_types::v10::agent_to_renderer::AgentToRendererMessage;
use futures::StreamExt;
use rig::{
    ErrorKind,
    agent::MultiTurnStreamItem,
    completion::{FinishReason, PromptError},
    streaming::{Item, StreamEvent},
};
use serde::Deserialize;
use serde_json::Value;

use crate::events::{AssistantPayload, OutcomeStatus};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Frame {
    Parsed(Value),
    Rejected { reason: String },
}

#[derive(Debug, Default)]
pub(super) struct LineFramer {
    buffer: String,
    started: bool,
}

impl LineFramer {
    pub(super) fn push(&mut self, chunk: &str) -> Vec<Frame> {
        let mut frames = Vec::new();
        let mut data = std::mem::take(&mut self.buffer);
        if !self.started && !chunk.is_empty() {
            self.started = true;
            data.push_str(chunk.strip_prefix('\u{FEFF}').unwrap_or(chunk));
        } else {
            data.push_str(chunk);
        }

        let mut start = 0;
        while let Some(rel) = data[start..].find('\n') {
            let end = start + rel;
            let line = data[start..end]
                .strip_suffix('\r')
                .unwrap_or(&data[start..end]);
            if !line.trim().is_empty() {
                frames.push(self.classify_line(line));
            }
            start = end + 1;
        }
        if start > 0 {
            data.drain(..start);
        }

        self.buffer = data;
        frames
    }

    fn finalize(&mut self) -> Vec<Frame> {
        let mut frames = Vec::new();
        let line = std::mem::take(&mut self.buffer);
        let line = line.strip_suffix('\r').unwrap_or(&line);
        if !line.trim().is_empty() {
            frames.push(self.classify_line(line));
        }
        self.buffer.clear();
        self.started = false;
        frames
    }

    fn abandon(&mut self) {
        self.buffer.clear();
        self.started = false;
    }

    fn classify_line(&self, line: &str) -> Frame {
        match serde_json::from_str::<Value>(line) {
            Ok(value) => Frame::Parsed(value),
            Err(err) => Frame::Rejected {
                reason: format!("{err}\n{line}"),
            },
        }
    }
}

#[derive(Default)]
pub(super) struct TurnReport {
    accepted: u32,
    rejected: u32,
    failures: Vec<String>,
    succeeded: bool,
    truncated: bool,
    cancelled: bool,
}

impl TurnReport {
    pub(super) async fn consume(
        mut stream: impl futures::Stream<Item = Result<MultiTurnStreamItem, PromptError>> + Unpin,
        catalog: &Value,
        emit: &Arc<dyn Fn(AssistantPayload) + Send + Sync>,
    ) -> Self {
        let mut framer = LineFramer::default();
        let mut report = TurnReport::default();
        while let Some(item) = stream.next().await {
            match item {
                Ok(MultiTurnStreamItem::StreamAssistantItem(Item::Event(StreamEvent::Text {
                    text,
                    ..
                }))) => {
                    let frames = framer.push(&text);
                    report.ingest(frames, catalog, emit);
                }
                Ok(MultiTurnStreamItem::CompletionCall(call)) => {
                    report.truncated = call
                        .finish_reason
                        .as_ref()
                        .is_some_and(FinishReason::truncated_output);
                    if matches!(call.finish_reason, Some(FinishReason::ToolCalls)) {
                        report.rejected = 0;
                        report.failures.clear();
                        framer.abandon();
                    } else if report.truncated {
                        framer.abandon();
                    }
                }
                Ok(MultiTurnStreamItem::FinalResponse(_)) => report.succeeded = true,
                Ok(MultiTurnStreamItem::ToolCall { .. }) => {
                    report.rejected = 0;
                    report.failures.clear();
                    framer.abandon();
                }
                Ok(MultiTurnStreamItem::ModelTurnRetried { .. }) => {
                    report.truncated = false;
                    report.rejected = 0;
                    report.failures.clear();
                    framer.abandon();
                }
                Ok(_) => {}
                Err(err) => {
                    report.cancelled = matches!(err, PromptError::Cancelled { .. });
                    if !report.cancelled {
                        match err {
                            PromptError::Report(error) if error.kind == ErrorKind::Provider => {
                                report.failures.push(error.message)
                            }
                            PromptError::MaxTurns { .. } => report
                                .failures
                                .push("The assistant reached its turn limit.".into()),
                            _ => log::error!("assistant stream error: {err}"),
                        }
                    }
                    framer.abandon();
                    break;
                }
            }
        }
        if report.succeeded && !report.cancelled && !report.truncated {
            let frames = framer.finalize();
            report.ingest(frames, catalog, emit);
        }
        report
    }

    pub(super) fn into_payload(self) -> AssistantPayload {
        AssistantPayload::Outcome {
            status: self.status(),
            accepted: self.accepted,
            rejected: self.rejected,
            failures: self.failures,
        }
    }

    pub(super) fn repair_prompt(&self) -> Option<String> {
        if self.failures.is_empty() || !self.succeeded || self.truncated {
            return None;
        }
        let listed = self.failures.join("\n- ");
        Some(format!(
            "Your previous response contained invalid A2UI messages. Rejection reasons:\n- {listed}\nRe-emit ONLY the invalid messages as corrected JSONL: one compact A2UI 1.0 envelope per line, newline-terminated, no arrays, no code fences. Do not re-emit createSurface for a surface that already exists."
        ))
    }

    fn status(&self) -> OutcomeStatus {
        if self.cancelled {
            OutcomeStatus::Cancelled
        } else if !self.succeeded {
            if self.accepted > 0 {
                OutcomeStatus::Partial
            } else {
                OutcomeStatus::Failed
            }
        } else if !self.failures.is_empty() {
            if self.accepted == 0 {
                OutcomeStatus::Failed
            } else {
                OutcomeStatus::Partial
            }
        } else if self.truncated || self.accepted == 0 {
            OutcomeStatus::Partial
        } else {
            OutcomeStatus::Completed
        }
    }

    pub(super) fn merge_repair(&mut self, repair: Self) {
        self.accepted += repair.accepted;
        if repair.rejected > 0
            || (repair.accepted > 0 && repair.succeeded && !repair.truncated && !repair.cancelled)
        {
            self.rejected = repair.rejected;
            self.failures = repair.failures;
        } else if !repair.succeeded {
            self.failures.extend(repair.failures);
        }
        self.succeeded = repair.succeeded;
        self.truncated = repair.truncated;
        self.cancelled = repair.cancelled;
    }

    fn ingest(
        &mut self,
        frames: Vec<Frame>,
        catalog_schema: &Value,
        emit: &Arc<dyn Fn(AssistantPayload) + Send + Sync>,
    ) {
        for frame in frames {
            match frame {
                Frame::Parsed(value) => {
                    let validation = AgentToRendererMessage::deserialize(&value)
                        .map_err(A2uiError::Serialization)
                        .and_then(|message| {
                            let surface_id = message
                                .create_surface
                                .as_ref()
                                .map(|s| s.surface_id.as_str())
                                .or_else(|| {
                                    message
                                        .update_components
                                        .as_ref()
                                        .map(|u| u.surface_id.as_str())
                                })
                                .or_else(|| {
                                    message
                                        .update_data_model
                                        .as_ref()
                                        .map(|u| u.surface_id.as_str())
                                })
                                .or_else(|| {
                                    message
                                        .delete_surface
                                        .as_ref()
                                        .map(|d| d.surface_id.as_str())
                                })
                                .or_else(|| {
                                    message
                                        .call_renderer_function
                                        .as_ref()
                                        .and_then(|c| c.surface_id.as_ref().map(|id| id.as_str()))
                                })
                                .unwrap_or("");
                            validate_agent_message_v10(&message, catalog_schema, surface_id)
                        });
                    match validation {
                        Ok(()) => {
                            self.accepted += 1;
                            emit(AssistantPayload::Message(value));
                        }
                        Err(err) => {
                            let reason = match err {
                                A2uiError::Validation(errors) => errors.iter().enumerate().fold(
                                    String::new(),
                                    |mut buf, (i, e)| {
                                        if i > 0 {
                                            buf.push_str("; ");
                                        }
                                        let _ = if e.path.is_empty() {
                                            write!(buf, "[{}] {}", e.code, e.message)
                                        } else {
                                            write!(buf, "[{}] {}: {}", e.code, e.path, e.message)
                                        };
                                        buf
                                    },
                                ),
                                other => other.to_string(),
                            };
                            let reason = format!("{reason}\n{value}");
                            log::warn!("rejected A2UI frame: {reason}");
                            self.rejected += 1;
                            self.failures.push(reason);
                        }
                    }
                }
                Frame::Rejected { reason } => {
                    log::warn!("rejected A2UI frame: {reason}");
                    self.rejected += 1;
                    self.failures.push(reason);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receives_chunks_splits_sequences_and_flags_invalid() {
        let mut framer = LineFramer::default();

        let frames = framer
            .push("{\"version\":\"1.0\",\"updateDataModel\":{\"surfaceId\":\"s\",\"path\":\"/a\",");
        assert!(
            frames.is_empty(),
            "an incomplete line must be held, not emitted"
        );

        let frames = framer.push("\"value\":1}}\n");
        assert_eq!(frames.len(), 1);
        match &frames[0] {
            Frame::Parsed(value) => assert_eq!(value["version"], "1.0"),
            other => panic!("expected a parsed sequence, got {other:?}"),
        }

        let frames = framer.push("{not json}\n");
        assert_eq!(frames.len(), 1);
        assert!(
            matches!(&frames[0], Frame::Rejected { .. }),
            "a malformed line must be flagged, got {:?}",
            frames[0]
        );

        let frames = framer.push("{\"version\":\"1.0\",\"deleteSurface\":{\"surfaceId\":\"s\"}}\n");
        assert_eq!(frames.len(), 1);
        assert!(matches!(&frames[0], Frame::Parsed(_)));
    }
}
