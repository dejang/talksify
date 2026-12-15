use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};
use thiserror::Error;
use toml_edit::{DocumentMut, Item, de, ser, value};

use crate::{assistant::AssistantOptions, provider::ProviderSettings, theme::Theme};

/// Where the user's settings file lives, if the platform has a config directory.
pub(crate) fn config_path() -> Option<PathBuf> {
    let mut path = crate::storage_dir()?;
    path.push("config.toml");
    Some(path)
}

#[derive(Debug, Error)]
pub(crate) enum ConfigError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Decode(#[from] de::Error),
    #[error(transparent)]
    Encode(#[from] ser::Error),
    #[error("{0}")]
    Invalid(&'static str),
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct AssistantSettings {
    #[serde(flatten)]
    pub connection: ProviderSettings,
    #[serde(flatten)]
    pub options: AssistantOptions,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct Config {
    hotkey: Shortcut,
    audio_device: Option<String>,
    assist_hotkey: Shortcut,
    #[serde(flatten)]
    assistant: AssistantSettings,
    theme: Theme,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space),
            audio_device: None,
            assist_hotkey: Shortcut::new(Some(Modifiers::SHIFT | Modifiers::ALT), Code::Space),
            assistant: AssistantSettings::default(),
            theme: Theme::default(),
        }
    }
}

fn read_document(path: &Path) -> Result<DocumentMut, ConfigError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text.parse::<DocumentMut>().map_err(de::Error::from)?),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(DocumentMut::new()),
        Err(err) => Err(err.into()),
    }
}

impl Config {
    pub(crate) fn startup() -> Self {
        config_path().map_or_else(Self::default, |path| {
            Self::load(&path).unwrap_or_else(|err| {
                log::warn!("[config] using defaults, could not read config.toml: {err}");
                Self::default()
            })
        })
    }

    pub(crate) fn load(path: &Path) -> Result<Self, ConfigError> {
        Ok(de::from_document(read_document(path)?)?)
    }

    pub(crate) fn set_assistant(
        &mut self,
        path: &Path,
        settings: &AssistantSettings,
    ) -> Result<(), ConfigError> {
        settings
            .connection
            .model_id()
            .map_err(ConfigError::Invalid)?;
        self.assistant =
            Self::save_changes(path, ser::to_document(settings)?.into_table())?.assistant;
        Ok(())
    }

    pub(crate) fn set_theme(&mut self, path: &Path, theme: Theme) -> Result<(), ConfigError> {
        self.theme = Self::save_changes(path, [("theme", value(theme.id_and_label().0))])?.theme;
        Ok(())
    }

    fn save_changes<K: AsRef<str>>(
        path: &Path,
        changes: impl IntoIterator<Item = (K, Item)>,
    ) -> Result<Self, ConfigError> {
        let mut document = read_document(path)?;
        for (key, mut saved) in changes {
            let key = key.as_ref();
            if let Some(current) = document.get(key).and_then(Item::as_value)
                && let Some(updated) = saved.as_value_mut()
            {
                *updated.decor_mut() = current.decor().clone();
            }
            document[key] = saved;
        }
        let text = document.to_string();
        let config = de::from_document(document)?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, text)?;
        Ok(config)
    }

    pub(crate) fn hotkey(&self) -> Shortcut {
        self.hotkey
    }

    pub(crate) fn audio_device(&self) -> Option<&str> {
        self.audio_device.as_deref()
    }

    pub(crate) fn assistant_hotkey(&self) -> Shortcut {
        self.assist_hotkey
    }

    pub(crate) fn theme(&self) -> Theme {
        self.theme
    }

    pub fn assistant(&self) -> &AssistantSettings {
        &self.assistant
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{assistant::ThinkingLevel, provider::AssistantProvider};
    use rig::completion::Effort;

    fn comments(text: &str) -> Vec<&str> {
        text.lines()
            .filter_map(|line| line.find('#').map(|start| &line[start..]))
            .collect()
    }

    fn config_dir() -> PathBuf {
        std::env::temp_dir().join(format!(
            "talksify-config-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ))
    }

    fn local_settings() -> AssistantSettings {
        AssistantSettings {
            connection: ProviderSettings {
                base_url: Some("http://localhost:11434/v1".into()),
                model: Some("qwen3".into()),
                ..ProviderSettings::default()
            },
            options: AssistantOptions {
                thinking_level: ThinkingLevel::Effort(Effort::Low),
                parallelism: std::num::NonZeroUsize::new(8).unwrap(),
                max_repair_attempts: 0,
            },
        }
    }

    #[test]
    fn first_assistant_save_creates_a_config_from_missing_file_defaults() {
        let dir = config_dir();
        let path = dir.join("config.toml");
        let mut config = Config::load(&path).unwrap();
        let mut settings = AssistantSettings::default();
        assert_eq!(config.assistant(), &settings);
        assert!(!path.exists());

        settings.connection.base_url = Some("https://assistant.example/v1".into());
        settings.connection.model = Some("gemma3".into());
        config.set_assistant(&path, &settings).unwrap();
        assert_eq!(config.assistant(), &settings);
        assert_eq!(Config::load(&path).unwrap().assistant(), &settings);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn openai_requires_a_model_but_no_local_server() {
        let dir = config_dir();
        let path = dir.join("config.toml");
        let mut settings = AssistantSettings {
            connection: ProviderSettings {
                provider: AssistantProvider::OpenAI,
                openai_model: Some("gpt-5.2".into()),
                ..ProviderSettings::default()
            },
            ..AssistantSettings::default()
        };
        let mut config = Config::default();
        config.set_assistant(&path, &settings).unwrap();
        let saved = Config::load(&path).unwrap();
        assert_eq!(config.assistant(), &settings);
        assert_eq!(saved.assistant(), &settings);

        let original = fs::read_to_string(&path).unwrap();
        for model in [None, Some(String::new()), Some("  ".into())] {
            settings.connection.openai_model = model;
            assert!(matches!(
                config.set_assistant(&path, &settings),
                Err(ConfigError::Invalid(_))
            ));
            assert_eq!(config.assistant(), saved.assistant());
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reopening_openai_settings_keeps_both_models_and_options_in_the_flat_form() {
        let dir = config_dir();
        let path = dir.join("config.toml");
        let submitted = serde_json::json!({
            "provider": "openai",
            "openai_model": "gpt-5.2",
            "base_url": "http://localhost:11434/v1",
            "model": "qwen3",
            "thinking_level": "high",
            "parallelism": 8,
            "max_repair_attempts": 0,
        });

        let settings = AssistantSettings::deserialize(&submitted).unwrap();
        let mut config = Config::default();
        config.set_assistant(&path, &settings).unwrap();
        let reopened = Config::load(&path).unwrap();
        fs::remove_dir_all(dir).unwrap();

        assert_eq!(
            serde_json::to_value(reopened.assistant()).unwrap(),
            submitted
        );
    }

    #[test]
    fn flat_assistant_settings_reject_zero_parallelism() {
        let mut submitted = serde_json::to_value(local_settings()).unwrap();
        submitted["parallelism"] = serde_json::json!(0);
        assert!(AssistantSettings::deserialize(&submitted).is_err());
    }

    #[test]
    fn assistant_edits_survive_reload_without_losing_other_settings_or_comments() {
        let dir = config_dir();
        let path = dir.join("config.toml");
        let original = r#"theme = "pine"
audio_device = "USB Headset" # on the left port
future_setting = "keep me"
base_url = "http://localhost:8080/v1" # local server
model = "gemma3" # model ID
parallelism = 1 # page reads
max_repair_attempts = 4 # retries
"#;
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, original).unwrap();

        let mut config = Config::load(&path).unwrap();
        assert_eq!(
            config.assistant().options.thinking_level,
            ThinkingLevel::Effort(Effort::Low)
        );

        let mut edited = local_settings();
        for (level, keyword) in [
            (ThinkingLevel::ServerDefault, "default"),
            (ThinkingLevel::Off, "off"),
            (ThinkingLevel::Effort(Effort::High), "high"),
        ] {
            edited.options.thinking_level = level;
            config.set_assistant(&path, &edited).unwrap();
            for config in [&config, &Config::load(&path).unwrap()] {
                assert_eq!(config.assistant(), &edited);
                assert_eq!(config.theme(), Theme::Pine);
                assert_eq!(config.audio_device(), Some("USB Headset"));
            }

            let saved = fs::read_to_string(&path).unwrap();
            let document = saved.parse::<DocumentMut>().unwrap();
            assert_eq!(document["thinking_level"].as_str(), Some(keyword));
            assert_eq!(document["future_setting"].as_str(), Some("keep me"));
            assert_eq!(comments(&saved), comments(original));
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_assistant_edits_leave_the_previous_config_intact() {
        let dir = config_dir();
        let path = dir.join("config.toml");
        let original = "model = \"gemma3\"\n";
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, original).unwrap();
        let mut config = Config::load(&path).unwrap();
        let previous = config.assistant().clone();
        let mut bad_url = local_settings();
        bad_url.connection.base_url = Some("ftp://localhost".into());
        let mut empty_model = local_settings();
        empty_model.connection.model = Some("  ".into());
        for invalid in [bad_url, empty_model] {
            assert!(
                config.set_assistant(&path, &invalid).is_err(),
                "{invalid:?}"
            );
            assert_eq!(config.assistant(), &previous);
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_an_explicit_assistant_save_repairs_zero_parallelism() {
        let dir = config_dir();
        let path = dir.join("config.toml");
        let original = "parallelism = 0\n";
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, original).unwrap();

        assert!(Config::load(&path).is_err());
        let mut config = Config::default();
        assert!(config.set_theme(&path, Theme::Pine).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), original);

        let settings = local_settings();
        config.set_assistant(&path, &settings).unwrap();
        assert_eq!(config.assistant(), &settings);
        assert_eq!(Config::load(&path).unwrap().assistant(), &settings);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn malformed_config_is_neither_loaded_as_defaults_nor_overwritten() {
        let dir = config_dir();
        let path = dir.join("config.toml");
        let mut config = Config::default();
        let previous = local_settings();
        config.set_assistant(&path, &previous).unwrap();
        config.set_theme(&path, Theme::Slate).unwrap();
        let mut settings = local_settings();
        settings.connection.model = Some("gemma3".into());
        for malformed in ["model = \"unfinished", "audio_device = 42\n"] {
            fs::write(&path, malformed).unwrap();

            assert!(Config::load(&path).is_err(), "{malformed}");
            assert!(config.set_theme(&path, Theme::Pine).is_err(), "{malformed}");
            assert_eq!(config.theme(), Theme::Slate);
            assert_eq!(config.assistant(), &previous);
            assert_eq!(fs::read(&path).unwrap(), malformed.as_bytes());
            assert!(
                config.set_assistant(&path, &settings).is_err(),
                "{malformed}"
            );
            assert_eq!(config.assistant(), &previous);
            assert_eq!(config.theme(), Theme::Slate);
            assert_eq!(fs::read(&path).unwrap(), malformed.as_bytes());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saving_theme_preserves_external_assistant_edits_without_activating_them() {
        let dir = config_dir();
        let path = dir.join("config.toml");
        let cases = [
            ("no theme in the file", ""),
            (
                "theme already in the file",
                "theme = \"graphite\" # graphite, stone, slate or pine\n",
            ),
        ];

        fs::create_dir_all(&dir).unwrap();
        for (label, theme_line) in cases {
            let original = format!(
                r#"# Office laptop
hotkey = "Cmd+Shift+D"
assist_hotkey = "Ctrl+Shift+K"
{theme_line}
# The built-in microphone is too noisy
audio_device = "USB Headset" # on the left port
base_url = "http://localhost:11434/v1"
model = "qwen3"
parallelism = 8
max_repair_attempts = 5
# model = "gemma3"
"#
            );
            fs::write(&path, &original).unwrap();
            let mut active = Config::load(&path).unwrap();
            let before = active.assistant().clone();
            fs::write(
                &path,
                format!("{original}provider = \"openai\"\nopenai_model = \"gpt-5.2\"\n"),
            )
            .unwrap();

            active.set_theme(&path, Theme::Pine).unwrap();
            assert_eq!(active.theme(), Theme::Pine, "{label}");
            assert_eq!(active.assistant(), &before, "{label}");

            let saved = fs::read_to_string(&path).unwrap();
            let config = Config::load(&path).unwrap();
            assert_eq!(config.theme(), Theme::Pine, "{label}");
            assert_eq!(
                config.hotkey(),
                Shortcut::new(Some(Modifiers::SUPER | Modifiers::SHIFT), Code::KeyD),
                "{label}"
            );
            assert_eq!(
                config.assistant_hotkey(),
                Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyK),
                "{label}"
            );
            assert_eq!(config.audio_device(), Some("USB Headset"), "{label}");
            let mut expected = before;
            expected.connection.provider = AssistantProvider::OpenAI;
            expected.connection.openai_model = Some("gpt-5.2".into());
            assert_eq!(config.assistant(), &expected, "{label}");
            assert_eq!(comments(&saved), comments(&original), "{label}");
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
