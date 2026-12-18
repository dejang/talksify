use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread::{Builder, JoinHandle};

use rtrb::{Producer, RingBuffer};

use crate::audio_device::{AudioDevice, AudioProcessor, InputFormat, LevelMeter};
use crate::audio_source::AudioSource;
use crate::parakeet_stt::ParakeetStt;
use crate::raw_transcript::{RawTranscript, Transcript};
use crate::recording;
use crate::stt::Stt;
use crate::stt_worker::{SttCommand, SttWorker};
use crate::text_cleaner::TextCleaner;

#[derive(Debug, thiserror::Error)]
pub enum TranscriberError {
    #[error("init failed: {0}")]
    Init(String),
    #[error("already transcribing")]
    AlreadyRunning,
    #[error("not transcribing")]
    NotRunning,
    #[error("stop failed: {0}")]
    Stop(String),
}

struct WavRecording {
    tx: Producer<f32>,
    writer: JoinHandle<()>,
    dropped: usize,
}

impl WavRecording {
    fn start(path: PathBuf, fmt: InputFormat) -> Option<Self> {
        let cap = fmt.sample_rate as usize * usize::from(fmt.channels) * 10;
        let (tx, rx) = RingBuffer::new(cap);
        Builder::new()
            .name("audio-writer".into())
            .spawn(move || recording::write_wav(path, fmt, rx))
            .inspect_err(|e| log::error!("[recording] writer thread: {e}"))
            .ok()
            .map(|writer| Self {
                tx,
                writer,
                dropped: 0,
            })
    }

    fn write(&mut self, audio: &[f32]) {
        self.dropped += self.tx.push_partial_slice(audio).1.len();
    }

    fn finish(self) {
        drop(self.tx);
        let _ = self.writer.join();
        if self.dropped > 0 {
            log::warn!("[recording] dropped {} samples", self.dropped);
        }
    }
}

pub struct Transcriber<A: AudioSource = AudioDevice> {
    is_recording: Arc<AtomicBool>,
    audio_handle: Option<JoinHandle<()>>,
    stt_handle: Option<JoinHandle<()>>,
    stt_tx: std::sync::mpsc::Sender<SttCommand>,
    raw_transcript: Arc<Mutex<RawTranscript>>,
    cleaner: TextCleaner,
    make_source: Arc<dyn Fn() -> A + Send + Sync>,
    stt_rate: u32,
    on_level: Arc<dyn Fn(f32) + Send + Sync>,
}

impl Transcriber<AudioDevice> {
    /// Builds a transcriber using the selected microphone.
    /// # Errors
    /// Returns an initialization error if model loading or the STT thread fails.
    pub fn with_default(
        model_dir: &Path,
        audio_device: Option<String>,
        on_level: Arc<dyn Fn(f32) + Send + Sync>,
    ) -> Result<Self, TranscriberError> {
        Self::new(
            model_dir,
            move || AudioDevice::new(audio_device.clone()),
            on_level,
        )
    }
}

impl<A: AudioSource + 'static> Transcriber<A> {
    /// `on_level` receives loudness (0..=1) about 20 times a second while recording.
    /// # Errors
    /// Returns an initialization error if model loading or the STT thread fails.
    pub fn new(
        model_dir: &Path,
        make_source: impl Fn() -> A + Send + Sync + 'static,
        on_level: Arc<dyn Fn(f32) + Send + Sync>,
    ) -> Result<Self, TranscriberError> {
        let cleaner = TextCleaner::new(model_dir);
        Self::with_cleaner(model_dir, cleaner, make_source, on_level)
    }

    /// Builds a transcriber using a pre-initialized [`TextCleaner`].
    /// # Errors
    /// Returns an initialization error if STT model loading or the STT thread fails.
    pub fn with_cleaner(
        model_dir: &Path,
        cleaner: TextCleaner,
        make_source: impl Fn() -> A + Send + Sync + 'static,
        on_level: Arc<dyn Fn(f32) + Send + Sync>,
    ) -> Result<Self, TranscriberError> {
        let mut stt = ParakeetStt::new(model_dir)
            .ok_or_else(|| TranscriberError::Init("failed to load STT model".into()))?;
        let stt_rate = stt.sample_rate();
        let raw_transcript = Arc::new(Mutex::new(RawTranscript::default()));

        stt.subscribe(Box::new({
            let transcript = Arc::clone(&raw_transcript);
            move |text: String| {
                if let Ok(mut t) = transcript.lock() {
                    t.push_words(text);
                }
            }
        }));

        let (stt_tx, stt_rx) = channel::<SttCommand>();
        let worker = SttWorker::new(stt, stt_rx);

        let stt_handle = Builder::new()
            .name("stt-warm".into())
            .spawn(move || worker.run())
            .map_err(|e| TranscriberError::Init(format!("stt thread: {e}")))?;

        Ok(Self {
            is_recording: Arc::new(AtomicBool::new(false)),
            audio_handle: None,
            stt_handle: Some(stt_handle),
            stt_tx,
            raw_transcript,
            cleaner,
            make_source: Arc::new(make_source),
            stt_rate,
            on_level,
        })
    }

    /// # Errors
    /// Returns an error if already recording or a worker cannot start.
    pub fn start_transcribing(
        &mut self,
        save_audio_to: Option<PathBuf>,
    ) -> Result<(), TranscriberError> {
        if self.is_recording.load(Ordering::Relaxed) {
            return Err(TranscriberError::AlreadyRunning);
        }

        log::info!("[transcriber] starting");
        let (ready, startup) = channel();
        let is_recording = Arc::clone(&self.is_recording);
        let make_source = Arc::clone(&self.make_source);
        let stt_rate = self.stt_rate;
        let on_level = Arc::clone(&self.on_level);

        let handle = Builder::new()
            .name("audio-consumer".into())
            .spawn(move || {
                let mut device = make_source();
                let mut consumer = match device.start_capture() {
                    Ok(consumer) => consumer,
                    Err(error) => {
                        let _ = ready.send(Err(TranscriberError::Init(error.to_string())));
                        return;
                    }
                };
                let mut buf = [0f32; 480];
                let format = device.input_format();
                let Some((format, mut processor)) =
                    format.and_then(|f| Some((f, AudioProcessor::new(f, stt_rate, buf.len())?)))
                else {
                    let _ = device.stop_capture();
                    let _ = ready.send(Err(TranscriberError::Init(format!(
                        "cannot process {format:?} into {stt_rate} Hz mono"
                    ))));
                    return;
                };
                let mut meter = LevelMeter::new(
                    format.sample_rate as usize * usize::from(format.channels) / 20,
                    -55.0,
                    45.0,
                );
                let (mut audio_tx, audio_rx) = RingBuffer::new(stt_rate as usize * 10);
                is_recording.store(true, Ordering::Relaxed);
                let _ = ready.send(Ok(audio_rx));
                let mut rec = save_audio_to.and_then(|path| WavRecording::start(path, format));

                let mut total_samples: u64 = 0;
                let mut dropped = 0;
                let mut last_log = std::time::Instant::now();

                let mut draining = false;
                loop {
                    if !draining
                        && (!is_recording.load(Ordering::Relaxed) || audio_tx.is_abandoned())
                    {
                        let _ = device.stop_capture();
                        draining = true;
                    }
                    let (samples, _) = consumer.pop_partial_slice(&mut buf);
                    if samples.is_empty() {
                        if draining {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(1));
                        continue;
                    }
                    total_samples += samples.len() as u64;
                    if let Some(recording) = &mut rec {
                        recording.write(samples);
                    }
                    if !draining && let Some(level) = meter.push(samples) {
                        on_level(level);
                    }
                    let audio = processor.process(samples);
                    if last_log.elapsed().as_secs() >= 2 {
                        log::info!("[audio] {total_samples} samples captured");
                        last_log = std::time::Instant::now();
                    }
                    dropped += audio_tx.push_partial_slice(audio).1.len();
                }
                dropped += audio_tx.push_partial_slice(processor.finish()).1.len();
                if let Some(recording) = rec {
                    recording.finish();
                }
                if dropped > 0 {
                    log::warn!("[audio] STT fell behind, dropped {dropped} samples");
                }
                log::info!("[audio] stopped, {total_samples} total samples");
            })
            .map_err(|e| TranscriberError::Init(format!("audio thread: {e}")))?;

        let started = startup
            .recv()
            .map_err(|e| TranscriberError::Init(format!("audio thread: {e}")))?
            .and_then(|audio| {
                self.stt_tx
                    .send(SttCommand::Audio(audio))
                    .map_err(|e| TranscriberError::Init(format!("stt send: {e}")))
            });
        if let Err(error) = started {
            self.is_recording.store(false, Ordering::Relaxed);
            let _ = handle.join();
            return Err(error);
        }
        self.audio_handle = Some(handle);
        Ok(())
    }

    fn finish_recording(&mut self, strict: bool) -> Result<Transcript, TranscriberError> {
        if !self.is_recording.load(Ordering::Relaxed) {
            return Err(TranscriberError::NotRunning);
        }

        log::info!("[transcriber] stopping");
        self.is_recording.store(false, Ordering::Relaxed);

        if let Some(handle) = self.audio_handle.take() {
            let _ = handle.join();
        }

        // STT drains the completed ring buffer, flushes, then signals done.
        let (done_tx, done_rx) = channel::<()>();
        self.stt_tx
            .send(SttCommand::Flush(done_tx))
            .map_err(|e| TranscriberError::Stop(format!("stt send: {e}")))?;
        let _ = done_rx.recv();

        let raw_text = self
            .raw_transcript
            .lock()
            .map_err(|e| TranscriberError::Stop(format!("lock: {e}")))?
            .take_text();
        let cleaned = if strict {
            self.cleaner
                .try_clean(&raw_text)
                .map_err(TranscriberError::Stop)?
        } else {
            self.cleaner.clean(&raw_text)
        };
        log::info!("[transcriber] cleaned: {cleaned:?}");
        Ok(Transcript {
            raw: raw_text,
            cleaned,
        })
    }

    /// # Errors
    /// Returns an error if idle or flushing the transcript fails.
    pub fn stop_transcribing(&mut self) -> Result<Transcript, TranscriberError> {
        self.finish_recording(false)
    }

    /// Stops recording and propagates local LLM load or inference errors instead of falling back.
    /// # Errors
    /// Returns an error if idle, flushing fails, or LLM cleanup fails.
    pub fn stop_transcribing_strict(&mut self) -> Result<Transcript, TranscriberError> {
        self.finish_recording(true)
    }

    #[must_use]
    pub fn is_transcribing(&self) -> bool {
        self.is_recording.load(Ordering::Relaxed)
    }
}

impl<A: AudioSource> Drop for Transcriber<A> {
    fn drop(&mut self) {
        self.is_recording.store(false, Ordering::Relaxed);
        if let Some(handle) = self.audio_handle.take() {
            let _ = handle.join();
        }
        let _ = self.stt_tx.send(SttCommand::Shutdown);
        if let Some(handle) = self.stt_handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use cpal::Sample;

    use super::*;
    use crate::parakeet_stt::tests::{say, synthesize_in};
    use crate::{AudioError, HeapCons};

    #[derive(Default)]
    struct TestSource {
        samples: Arc<[f32]>,
        format: Option<InputFormat>,
        producer: Option<Producer<f32>>,
    }

    impl AudioSource for TestSource {
        fn start_capture(&mut self) -> Result<HeapCons<f32>, AudioError> {
            self.format.ok_or(AudioError::DeviceUnavailable)?;
            let (mut producer, consumer) = RingBuffer::new(self.samples.len());
            let head = &self.samples[..self.samples.len() / 2];
            producer.push_entire_slice(head).unwrap();
            self.producer = Some(producer);
            Ok(consumer)
        }

        fn stop_capture(&mut self) -> Result<(), AudioError> {
            let tail = &self.samples[self.samples.len() / 2..];
            let mut producer = self.producer.take().unwrap();
            producer.push_entire_slice(tail).unwrap();
            Ok(())
        }

        fn input_format(&self) -> Option<InputFormat> {
            self.format
        }
    }

    struct TranscriberHarness {
        transcriber: Transcriber<TestSource>,
        input: Arc<Mutex<TestSource>>,
    }

    impl TranscriberHarness {
        fn new() -> Self {
            let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../models");
            let input = Arc::new(Mutex::new(TestSource::default()));
            let source = Arc::clone(&input);
            let transcriber = Transcriber::new(
                &models,
                move || std::mem::take(&mut *source.lock().unwrap()),
                Arc::new(|_| {}),
            )
            .unwrap();
            Self { transcriber, input }
        }

        fn prepare(&self, samples: Arc<[f32]>, format: Option<InputFormat>) {
            let mut input = self.input.lock().unwrap();
            input.samples = samples;
            input.format = format;
        }

        fn transcribe(&mut self, samples: impl Into<Arc<[f32]>>, format: InputFormat) -> String {
            self.prepare(samples.into(), Some(format));
            assert!(self.transcriber.stop_transcribing().is_err());
            self.transcriber.start_transcribing(None).unwrap();
            assert!(self.transcriber.is_transcribing());
            assert!(self.transcriber.start_transcribing(None).is_err());
            let text = self.transcriber.stop_transcribing().unwrap();
            assert!(!self.transcriber.is_transcribing());
            text.cleaned.to_lowercase()
        }
    }

    #[test]
    #[ignore = "loads the bundled STT and LLM models"]
    fn retries_failed_capture_and_saves_native_audio_through_stop() {
        let mut harness = TranscriberHarness::new();
        let stereo = InputFormat {
            sample_rate: 48_000,
            channels: 2,
        };
        let samples: Arc<[f32]> = (-512i16..512).map(f32::from_sample).collect();
        for invalid in [
            None,
            Some(InputFormat {
                channels: 0,
                ..stereo
            }),
            Some(InputFormat {
                sample_rate: 99,
                ..stereo
            }),
        ] {
            harness.prepare(Arc::clone(&samples), invalid);
            assert!(matches!(
                harness.transcriber.start_transcribing(None),
                Err(TranscriberError::Init(_))
            ));
            assert!(!harness.transcriber.is_transcribing());

            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("dictation.wav");
            harness.prepare(Arc::clone(&samples), Some(stereo));
            harness
                .transcriber
                .start_transcribing(Some(path.clone()))
                .unwrap();
            harness.transcriber.stop_transcribing().unwrap();
            assert!(!harness.transcriber.is_transcribing());

            let mut wav = hound::WavReader::open(path).unwrap();
            let spec = wav.spec();
            assert_eq!(spec.channels, stereo.channels);
            assert_eq!(spec.sample_rate, stereo.sample_rate);
            assert_eq!(spec.bits_per_sample, 32);
            assert_eq!(spec.sample_format, hound::SampleFormat::Float);
            let actual = wav.samples::<f32>().map(Result::unwrap);
            assert!(actual.eq(samples.iter().copied()));
        }
    }

    #[test]
    #[ignore = "loads the bundled STT and LLM models and uses macOS `say`"]
    fn transcribes_other_languages() {
        let mut harness = TranscriberHarness::new();
        let format = InputFormat {
            sample_rate: 16_000,
            channels: 1,
        };
        let cases: &[(&str, &str, &[&str])] = &[
            (
                "Anna",
                "Morgen treffen wir uns um zehn Uhr im Büro.",
                &["morgen", "uns um", "büro"],
            ),
            (
                "Jacques",
                "Demain, nous avons une réunion avec toute l'équipe.",
                &["demain", "équipe"],
            ),
            (
                "Mónica",
                "Mañana enviaré el informe al cliente.",
                &["mañana", "informe"],
            ),
            (
                "Alice",
                "Domani mattina finiamo il progetto.",
                &["domani", "progetto"],
            ),
        ];
        for (voice, speech, words) in cases {
            let out = harness.transcribe(synthesize_in(Some(voice), speech), format);
            for word in *words {
                assert!(out.contains(word), "{voice}: {out:?}, missing {word:?}");
            }
        }
    }

    #[test]
    #[ignore = "loads the bundled STT and LLM models and uses macOS `say`"]
    fn transcribes_common_device_formats() {
        let mut harness = TranscriberHarness::new();
        let mut mono = Vec::new();
        let mut samples = Vec::new();
        for (data_format, sample_rate, channels) in [
            ("LEI16@24000", 24_000, 1),
            ("LEF32@44100", 44_100, 2),
            ("LEI16@48000", 48_000, 2),
        ] {
            let bytes = say(
                "The tests pass locally, but on the build server they time out.",
                data_format,
                None,
            );
            mono.clear();
            if data_format.starts_with("LEI16") {
                mono.extend(
                    bytes
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| f32::from_sample(i16::from_le_bytes(*b))),
                );
            } else {
                mono.extend(
                    bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|b| f32::from_le_bytes(*b)),
                );
            }
            samples.clear();
            samples.extend(
                mono.iter()
                    .flat_map(|&s| [s, 0.5 * s].into_iter().take(usize::from(channels))),
            );
            let format = InputFormat {
                sample_rate,
                channels,
            };
            let out = harness.transcribe(samples.as_slice(), format);
            assert!(out.contains("build server"), "{data_format}: {out:?}");
        }
    }

    // Input speech and required/forbidden output phrases, including a pause inside a negation.
    #[test]
    #[ignore = "loads the bundled STT, VAD and LLM models and uses macOS `say`"]
    fn speech_to_clean_text() {
        let mut harness = TranscriberHarness::new();
        let format = InputFormat {
            sample_rate: 16_000,
            channels: 1,
        };
        let cases: &[(&str, &[&str], &[&str])] = &[
            (
                "So the plan is. One, we refactor the parser. Two, we add more tests. \
                 Three, we ship it on Friday.",
                &["1. ", "\n2. ", "\n3. "],
                &[],
            ),
            (
                "There are a few things we need to buy. Milk, eggs, bread, and coffee.",
                &["- milk", "\n- eggs", "\n- bread", "\n- coffee"],
                &[],
            ),
            (
                "So these are small text improvements that are rewrites, but they're not \
                 complete rewrites, if that makes any sense.",
                &["not complete rewrites"],
                &["would be"],
            ),
            (
                "So these are small text improvements that are rewrites, but they're not \
                 [[slnc 800]] complete rewrites, if that makes any sense.",
                &["not complete rewrites"],
                &["would be"],
            ),
            (
                "Um, I think we should, uh, push the release to Monday.",
                &["i think we should push the release to monday"],
                &[],
            ),
            (
                "The problem is this. The build takes way too long on CI.",
                &["this: the build"],
                &[],
            ),
        ];

        for (speech, must, must_not) in cases {
            let out = harness.transcribe(synthesize_in(None, speech), format);
            for phrase in *must {
                assert!(
                    out.contains(phrase),
                    "{speech:?} -> {out:?}, missing {phrase:?}"
                );
            }
            for phrase in *must_not {
                assert!(
                    !out.contains(phrase),
                    "{speech:?} -> {out:?}, unwanted {phrase:?}"
                );
            }
        }
    }
}
