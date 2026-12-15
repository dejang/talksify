use std::borrow::Cow;
use std::time::Duration;

use talksify_core::Transcript;

use crate::dump::RecordingName;

/// Result of transcribing or replaying one corpus sample.
pub(crate) struct TranscribedSample {
    pub(crate) duration_secs: f64,
    pub(crate) expected: String,
    pub(crate) transcript: Transcript,
    pub(crate) wait: Duration,
}

/// Corpus item evaluated by the harness with an unambiguous report/dump name.
pub(crate) trait SampleItem {
    fn sample_name(&self) -> Cow<'_, RecordingName>;
}

/// Evaluates one corpus item (a WAV/TXT pair or dumped raw entry) into a scored sample.
pub(crate) trait SampleRunner<T> {
    fn run_sample(&mut self, item: &T) -> Result<TranscribedSample, String>;
}
