pub enum Event {
    AudioLevel,
    App,
    Assistant,
    AssistantAction,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type", content = "data")]
pub enum AppPayload {
    #[serde(rename = "dictation-started")]
    DictationStarted,
    #[serde(rename = "dictation-transcribing")]
    DictationTranscribing,
    #[serde(rename = "dictation-stopped")]
    DictationStopped,
    #[serde(rename = "assistant-started")]
    AssistantStarted(String),
    #[serde(rename = "assistant-window-expanded")]
    AssistantWindowExpanded,
    #[serde(rename = "assistant-closed")]
    AssistantClosed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OutcomeStatus {
    Completed,
    Partial,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type", content = "data")]
pub enum AssistantPayload {
    #[serde(rename = "assistant-message")]
    Message(serde_json::Value),
    #[serde(rename = "assistant-thinking")]
    Thinking,
    #[serde(rename = "assistant-tool-call")]
    ToolCall(String),
    #[serde(rename = "assistant-idle")]
    Idle,
    #[serde(rename = "assistant-busy")]
    Busy,
    #[serde(rename = "assistant-outcome")]
    Outcome {
        status: OutcomeStatus,
        accepted: u32,
        rejected: u32,
        failures: Vec<String>,
    },
}

impl std::fmt::Display for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str((*self).into())
    }
}

impl From<Event> for String {
    fn from(value: Event) -> Self {
        <&str>::from(value).to_owned()
    }
}

impl From<Event> for &str {
    fn from(value: Event) -> Self {
        match value {
            Event::AudioLevel => "audio-level",
            Event::App => "app-event",
            Event::Assistant => "assistant-event",
            Event::AssistantAction => "assistant-action",
        }
    }
}

impl Copy for Event {}
impl Clone for Event {
    fn clone(&self) -> Self {
        *self
    }
}

pub trait AppEmitter {
    fn emit_app(&self, payload: AppPayload);
    fn emit_assistant(&self, payload: AssistantPayload);
}
