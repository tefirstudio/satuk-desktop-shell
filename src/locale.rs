#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use satuk::locale::{Catalog, primary_language};

const ENGLISH: &str = include_str!("../locales/en.toml");
const TURKISH: &str = include_str!("../locales/tr.toml");
const SOURCES: [(&str, &str); 2] = [("en", ENGLISH), ("tr", TURKISH)];
const DEFAULT: &str = "en";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Turkish,
}

impl Language {
    pub fn from_code(code: &str) -> Language {
        match code {
            "tr" => Language::Turkish,
            _ => Language::English,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::Turkish => "tr",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texts {
    language: String,
    entries: BTreeMap<String, String>,
    fallback: BTreeMap<String, String>,
}

impl Texts {
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Texts {
        let negotiated = Catalog::from_env(|name| get(name));
        Texts::load(negotiated.language())
    }

    pub fn system() -> Texts {
        Texts::from_env(|name| std::env::var(name).ok())
    }

    pub fn load(language: &str) -> Texts {
        let language = primary_language(language)
            .filter(|code| SOURCES.iter().any(|(known, _)| known == code))
            .unwrap_or_else(|| DEFAULT.to_string());
        let pick = |code: &str| -> BTreeMap<String, String> {
            SOURCES
                .iter()
                .find(|(known, _)| *known == code)
                .map(|(_, text)| parse_catalog(text))
                .unwrap_or_default()
        };
        let fallback = pick(DEFAULT);
        let entries = pick(&language);
        Texts {
            language,
            entries,
            fallback,
        }
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    pub fn ui_language(&self) -> Language {
        Language::from_code(&self.language)
    }

    pub fn text(&self, key: &str) -> String {
        self.entries
            .get(key)
            .or_else(|| self.fallback.get(key))
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    pub fn format(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut text = self.text(key);
        for (name, value) in args {
            let placeholder = format!("{{{name}}}");
            while text.contains(&placeholder) {
                text = text.replacen(&placeholder, value, 1);
            }
        }
        text
    }
}

pub fn parse_catalog(text: &str) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    if let Ok(document) = text.parse::<toml_edit::DocumentMut>() {
        for (key, item) in document.iter() {
            if let Some(value) = item.as_value().and_then(|value| value.as_str()) {
                entries.insert(key.to_string(), value.to_string());
            }
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_fallback_when_language_missing() {
        let texts = Texts::load("fr");
        assert_eq!(texts.language(), "en");
        assert_eq!(texts.ui_language(), Language::English);
        assert!(texts.text("shell.panel.launcher").contains("Applications"));
    }

    #[test]
    fn turkish_catalog_loads() {
        let texts = Texts::load("tr");
        assert_eq!(texts.language(), "tr");
        assert!(texts.text("shell.quick.title").contains("Hızlı ayarlar"));
        assert!(texts.text("shell.panel.volume").contains('ı'));
    }

    #[test]
    fn environment_order_matches_posix() {
        let texts = Texts::from_env(|name: &str| match name {
            "LC_ALL" => Some("tr_TR.UTF-8".to_string()),
            "LC_MESSAGES" => Some("en_US.UTF-8".to_string()),
            "LANG" => Some("en_US.UTF-8".to_string()),
            _ => None,
        });
        assert_eq!(texts.language(), "tr");
        let other = Texts::from_env(|name: &str| match name {
            "LC_ALL" => None,
            "LC_MESSAGES" => Some("C".to_string()),
            "LANG" => Some("en_GB.UTF-8".to_string()),
            "LANGUAGE" => Some("tr:en".to_string()),
            _ => None,
        });
        assert_eq!(other.language(), "tr");
        let fallback = Texts::from_env(|name: &str| match name {
            "LC_ALL" => Some("C".to_string()),
            "LANG" => None,
            _ => None,
        });
        assert_eq!(fallback.language(), "en");
    }

    #[test]
    fn format_replaces_placeholders() {
        let texts = Texts::load("en");
        let text = texts.format("shell.launch.failed", &[("id", "htop")]);
        assert_eq!(text, "htop could not be launched");
        let turkish = Texts::load("tr");
        let text = turkish.format("shell.launch.failed", &[("id", "htop")]);
        assert_eq!(text, "htop başlatılamadı");
    }
}
