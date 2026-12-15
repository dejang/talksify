use serde::{Deserialize, Serialize};
use tauri::utils::config::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Theme {
    Graphite,
    #[default]
    Stone,
    Slate,
    Pine,
}

impl Theme {
    pub(crate) fn id_and_label(self) -> (&'static str, &'static str) {
        match self {
            Theme::Graphite => ("graphite", "Graphite"),
            Theme::Stone => ("stone", "Stone"),
            Theme::Slate => ("slate", "Slate"),
            Theme::Pine => ("pine", "Pine"),
        }
    }

    pub(crate) fn background(self) -> Color {
        match self {
            Theme::Graphite => Color(0x1c, 0x1d, 0x20, 0xff),
            Theme::Stone => Color(0xe6, 0xe6, 0xe3, 0xff),
            Theme::Slate => Color(0x2b, 0x30, 0x3d, 0xff),
            Theme::Pine => Color(0x20, 0x2a, 0x27, 0xff),
        }
    }

    pub(crate) fn script(self) -> String {
        format!(
            "document.documentElement.dataset.theme = '{}'",
            self.id_and_label().0
        )
    }
}
