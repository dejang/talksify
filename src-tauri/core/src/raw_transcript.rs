/// Raw and cleaned text from one recording.
#[derive(Debug, Default, Clone)]
pub struct Transcript {
    /// The STT segments joined with spaces, before any cleanup.
    pub raw: String,
    /// The final text after cleanup.
    pub cleaned: String,
}

#[derive(Debug, Default)]
pub(crate) struct RawTranscript {
    sentences: Vec<String>,
}

impl RawTranscript {
    pub(crate) fn push_words(&mut self, words: String) {
        self.sentences.push(words);
    }

    pub(crate) fn take_text(&mut self) -> String {
        log::info!(
            "[transcriber] raw transcript ({} sentences): {:?}",
            self.sentences.len(),
            self.sentences
        );
        let text = self.sentences.join(" ");
        self.sentences.clear();
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_words_only_within_each_recording() {
        let mut rt = RawTranscript::default();
        rt.push_words("hello".into());
        rt.push_words("world".into());
        assert_eq!(rt.take_text(), "hello world");

        rt.push_words("goodbye".into());
        assert_eq!(rt.take_text(), "goodbye");
        assert_eq!(rt.take_text(), "");
    }
}
