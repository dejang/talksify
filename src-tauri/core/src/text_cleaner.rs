use std::path::Path;

use crate::gguf_path::LocalGguf;
use crate::llm_backend::MistralBackend;
use crate::llm_postprocessor::{LlmBackend, LlmPostProcessor};

fn load_backend(gguf: &LocalGguf) -> Result<Box<dyn LlmBackend>, String> {
    MistralBackend::load_and_warm(gguf).map(|backend| Box::new(backend) as Box<dyn LlmBackend>)
}

/// Cleans raw speech-to-text transcripts using the local LLM and formatting rules.
pub struct TextCleaner {
    llm: LlmPostProcessor,
}

impl TextCleaner {
    /// Loads and warms the LLM from `model_dir`, falling back to rule-based cleanup if missing.
    #[must_use]
    pub fn new(model_dir: &Path) -> Self {
        let mut llm = LlmPostProcessor::new(model_dir);
        match llm.warm_up(load_backend) {
            Ok(()) => Self::from_warmed(llm),
            Err(error) => {
                log::error!("{error}");
                Self { llm }
            }
        }
    }

    /// Loads and warms the LLM from `model_dir`, failing if a local model cannot be loaded.
    /// # Errors
    /// Returns an error if resolving, loading, or warming a local LLM failed.
    pub fn try_new(model_dir: &Path) -> Result<Self, String> {
        let mut llm = LlmPostProcessor::new(model_dir);
        llm.warm_up(load_backend)?;
        Ok(Self::from_warmed(llm))
    }

    fn from_warmed(llm: LlmPostProcessor) -> Self {
        if !llm.is_ready() {
            log::warn!("[text-cleaner] LLM unavailable; transcripts get basic cleanup only");
        }
        Self { llm }
    }

    /// Whether the local LLM loaded and warmed successfully.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.llm.is_ready()
    }

    /// Cleans a raw transcript string through the same pipeline used by [`crate::Transcriber`].
    #[must_use]
    pub fn clean(&self, raw: &str) -> String {
        self.llm.clean_transcript(raw)
    }

    /// Cleans a raw transcript string, propagating local LLM load or inference errors.
    /// # Errors
    /// Returns an error if the local LLM failed to load or failed during inference.
    pub fn try_clean(&self, raw: &str) -> Result<String, String> {
        self.llm.try_clean_transcript(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_cleans_text_without_model() {
        let cleaner = TextCleaner::try_new(Path::new("/nonexistent-talksify-models"))
            .unwrap_or_else(|error| panic!("unexpected load error: {error}"));
        assert!(!cleaner.is_ready());
        for (input, expected) in [
            ("", ""),
            ("   ", ""),
            (
                "um hello world. twelve files in dot wav.",
                "Hello world. 12 files in .wav.",
            ),
        ] {
            assert_eq!(cleaner.clean(input), expected, "{input:?}");
            assert_eq!(cleaner.try_clean(input), Ok(expected.into()), "{input:?}");
        }
    }

    #[test]
    fn reports_load_errors_while_preserving_fallback_clean() {
        let root = tempfile::TempDir::new().unwrap();

        let llm = root.path().join("qwen-0.6b");
        std::fs::create_dir(&llm).unwrap();
        std::fs::write(llm.join("model.gguf"), b"not-a-valid-gguf").unwrap();

        let Err(error) = TextCleaner::try_new(root.path()) else {
            panic!("expected corrupt model to fail strict startup");
        };
        assert!(error.contains("invalid GGUF magic"), "{error}");

        let cleaner = TextCleaner::new(root.path());
        assert!(!cleaner.is_ready());
        assert_eq!(cleaner.clean("um hello world."), "Hello world.");
        let error = cleaner.try_clean("um hello world.").unwrap_err();
        assert!(error.contains("invalid GGUF magic"), "{error}");
    }
}
