use std::sync::Arc;

use mistralrs::blocking::BlockingModel;
use mistralrs::{
    Choice, GgufModelBuilder, PrefixCacheCapacity, RequestBuilder, TextMessageRole, TextMessages,
};

use crate::gguf_path::LocalGguf;
use crate::llm_postprocessor::{Completion, LlmBackend};

/// Extracts normalized completion text and finish reason from the first chat response choice.
pub(crate) fn extract_choice(choice: Option<Choice>) -> Result<(String, String), String> {
    let (raw_text, finish_reason) = choice
        .and_then(|choice| Some((choice.message.content?, choice.finish_reason)))
        .ok_or_else(|| "LLM inference returned no completion content".to_string())?;
    let mut text = String::with_capacity(raw_text.len());
    for (i, line) in raw_text.trim().lines().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        text.push_str(line.trim_end());
    }
    Ok((text, finish_reason))
}

/// Local GGUF chat model executed through `mistralrs`.
pub(crate) struct MistralBackend {
    model: BlockingModel,
}

impl MistralBackend {
    pub(crate) fn load_and_warm(gguf: &LocalGguf) -> Result<Self, String> {
        log::info!("loading LLM from {}/{}", gguf.dir(), gguf.file());
        let start = std::time::Instant::now();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("runtime: {e}"))?;

        let builder = GgufModelBuilder::new(gguf.dir().to_owned(), vec![gguf.file().to_owned()])
            .without_paged_attn()
            .with_max_num_seqs(1)
            .with_prefix_cache_n(PrefixCacheCapacity::DISABLED);

        let model = rt
            .block_on(builder.build())
            .map_err(|e| format!("build: {e}"))?;
        let model = BlockingModel::new(model, Arc::new(rt));

        log::info!("[llm] model loaded in {:?}, warming...", start.elapsed());
        let warm_start = std::time::Instant::now();
        let warmup = RequestBuilder::from(
            TextMessages::new()
                .enable_thinking(false)
                .add_message(TextMessageRole::User, "hi"),
        )
        .set_deterministic_sampler()
        .set_sampler_max_len(8);

        model
            .send_chat_request(warmup)
            .map_err(|e| format!("warmup failed: {e}"))?;
        log::info!("[llm] warmup in {:?}", warm_start.elapsed());
        log::info!("[llm] ready (total {:?})", start.elapsed());
        Ok(Self { model })
    }
}

impl LlmBackend for MistralBackend {
    fn complete(&self, transcript: &str, prompt: &str) -> Result<Completion, String> {
        // Set the deterministic sampler before the token cap: it resets sampling parameters.
        // The cap stops a model that never ends.
        let request = RequestBuilder::from(
            TextMessages::new()
                .enable_thinking(false)
                .add_message(TextMessageRole::System, prompt)
                .add_message(
                    TextMessageRole::User,
                    format!("<transcript>\n{transcript}\n</transcript>"),
                ),
        )
        .set_deterministic_sampler()
        .set_sampler_max_len(transcript.split_whitespace().count() * 2 + 32);
        let response = self
            .model
            .send_chat_request(request)
            .map_err(|e| format!("LLM inference failed: {e}"))?;
        let (text, finish_reason) = extract_choice(response.choices.into_iter().next())?;
        Ok(Completion::new(text, finish_reason))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_extraction_normalizes_text_and_rejects_empty_responses() {
        type ChoiceCase = (
            Option<(Option<&'static str>, &'static str)>,
            Result<(&'static str, &'static str), &'static str>,
        );
        let choice_cases: &[ChoiceCase] = &[
            (None, Err("no completion content")),
            (Some((None, "stop")), Err("no completion content")),
            (
                Some((Some("  hello  \nworld  "), "stop")),
                Ok(("hello\nworld", "stop")),
            ),
            (
                Some((Some("Elementarsch"), "length")),
                Ok(("Elementarsch", "length")),
            ),
            (Some((Some("Partial"), "error")), Ok(("Partial", "error"))),
        ];
        for (input, expected_parse) in choice_cases {
            let choice = input.map(|(content, reason)| Choice {
                finish_reason: reason.into(),
                stop_sequence: None,
                index: 0,
                message: mistralrs::ResponseMessage {
                    content: content.map(str::to_owned),
                    role: "assistant".into(),
                    tool_calls: None,
                    reasoning_content: None,
                    audio: None,
                },
                logprobs: None,
            });
            match (extract_choice(choice), expected_parse) {
                (Ok((text, reason)), Ok((exp_text, exp_reason))) => {
                    assert_eq!(text, *exp_text);
                    assert_eq!(reason, *exp_reason);
                }
                (Err(err), Err(substr)) => {
                    assert!(err.contains(substr), "expected {substr:?}, got {err:?}");
                }
                (got, want) => panic!("extract_choice mismatch: got {got:?}, want {want:?}"),
            }
        }
    }
}
