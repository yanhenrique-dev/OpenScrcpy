//! Localization backed by JSON bundles embedded from `locales/`.
//!
//! Every non-English bundle is deep-merged over the English base at load time,
//! so a missing or empty translation falls back to English; a missing key
//! falls back to the key itself.

use std::sync::OnceLock;

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Locale {
    En,
    Fr,
    PtBr,
    ZhCn,
    ZhTw,
    Ru,
    Id,
    Ar,
}

impl Locale {
    pub const ALL: [Locale; 8] = [
        Locale::En,
        Locale::Fr,
        Locale::PtBr,
        Locale::ZhCn,
        Locale::ZhTw,
        Locale::Ru,
        Locale::Id,
        Locale::Ar,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Fr => "fr",
            Self::PtBr => "pt-BR",
            Self::ZhCn => "zh-CN",
            Self::ZhTw => "zh-TW",
            Self::Ru => "ru",
            Self::Id => "id",
            Self::Ar => "ar",
        }
    }

    pub fn parse_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::En),
            "fr" => Some(Self::Fr),
            "pt-BR" => Some(Self::PtBr),
            "zh-CN" => Some(Self::ZhCn),
            "zh-TW" => Some(Self::ZhTw),
            "ru" => Some(Self::Ru),
            "id" => Some(Self::Id),
            "ar" => Some(Self::Ar),
            _ => None,
        }
    }

    /// Maps a BCP-47 system locale tag to a supported bundle.
    pub fn from_system_tag(tag: &str) -> Option<Self> {
        let lower = tag.to_lowercase();
        if lower.is_empty() {
            return None;
        }
        if lower == "zh-tw"
            || lower.starts_with("zh-tw")
            || lower == "zh-hk"
            || lower.starts_with("zh-hk")
            || lower == "zh-mo"
            || lower.starts_with("zh-mo")
            || lower == "zh-hant"
            || lower.starts_with("zh-hant")
        {
            return Some(Self::ZhTw);
        }
        if lower == "zh-cn"
            || lower.starts_with("zh-cn")
            || lower == "zh-sg"
            || lower.starts_with("zh-sg")
            || lower == "zh-hans"
            || lower.starts_with("zh-hans")
            || lower.starts_with("zh")
        {
            return Some(Self::ZhCn);
        }
        if lower == "pt-br" || lower.starts_with("pt-br") || lower.starts_with("pt") {
            return Some(Self::PtBr);
        }
        if lower.starts_with("ru") {
            return Some(Self::Ru);
        }
        if lower.starts_with("fr") {
            return Some(Self::Fr);
        }
        if lower.starts_with("id") {
            return Some(Self::Id);
        }
        if lower.starts_with("ar") {
            return Some(Self::Ar);
        }
        if lower.starts_with("en") {
            return Some(Self::En);
        }
        None
    }

    pub fn is_rtl(self) -> bool {
        matches!(self, Self::Ar)
    }
}

fn locale_json(locale: Locale) -> &'static str {
    match locale {
        Locale::En => include_str!("../locales/en.json"),
        Locale::Fr => include_str!("../locales/fr.json"),
        Locale::PtBr => include_str!("../locales/pt-BR.json"),
        Locale::ZhCn => include_str!("../locales/zh-CN.json"),
        Locale::ZhTw => include_str!("../locales/zh-TW.json"),
        Locale::Ru => include_str!("../locales/ru.json"),
        Locale::Id => include_str!("../locales/id.json"),
        Locale::Ar => include_str!("../locales/ar.json"),
    }
}

fn english() -> &'static Value {
    static EN: OnceLock<Value> = OnceLock::new();
    EN.get_or_init(|| serde_json::from_str(locale_json(Locale::En)).expect("valid en locale"))
}

fn is_prototype_key(key: &str) -> bool {
    matches!(key, "__proto__" | "constructor" | "prototype")
}

fn deep_merge(base: &Value, override_value: &Value) -> Value {
    match (base, override_value) {
        (Value::Object(base_map), Value::Object(override_map)) => {
            let mut result = base_map.clone();
            for (key, override_val) in override_map {
                if is_prototype_key(key) {
                    continue;
                }
                let merged = match base_map.get(key) {
                    Some(base_val) if base_val.is_object() && override_val.is_object() => {
                        deep_merge(base_val, override_val)
                    }
                    _ => match override_val {
                        Value::Null => base_map.get(key).cloned().unwrap_or(Value::Null),
                        Value::String(s) if s.is_empty() => {
                            base_map.get(key).cloned().unwrap_or(Value::Null)
                        }
                        other => other.clone(),
                    },
                };
                result.insert(key.clone(), merged);
            }
            Value::Object(result)
        }
        _ => override_value.clone(),
    }
}

fn translations_for(locale: Locale) -> &'static Value {
    static BUNDLES: OnceLock<Vec<(Locale, Value)>> = OnceLock::new();
    let bundles = BUNDLES.get_or_init(|| {
        Locale::ALL
            .iter()
            .map(|&locale| {
                let value = if locale == Locale::En {
                    english().clone()
                } else {
                    let parsed: Value =
                        serde_json::from_str(locale_json(locale)).unwrap_or(Value::Null);
                    deep_merge(english(), &parsed)
                };
                (locale, value)
            })
            .collect()
    });
    bundles
        .iter()
        .find(|(candidate, _)| *candidate == locale)
        .map(|(_, value)| value)
        .unwrap_or_else(|| english())
}

fn resolve_by_path<'a>(source: &'a Value, path: &str) -> Option<&'a str> {
    if path.is_empty() {
        return None;
    }
    let mut current = source;
    for segment in path.split('.') {
        if is_prototype_key(segment) {
            return None;
        }
        current = current.as_object()?.get(segment)?;
    }
    current.as_str()
}

fn format_template(template: &str, vars: &[(&str, &str)]) -> String {
    if vars.is_empty() {
        return template.to_string();
    }
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let key = &after[..end];
        let valid = !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        let replacement = if valid && !is_prototype_key(key) {
            vars.iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| (*value).to_string())
        } else {
            None
        };
        match replacement {
            Some(value) => {
                out.push_str(&value);
            }
            None => {
                out.push('{');
                out.push_str(key);
                out.push('}');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

#[derive(Debug, Clone)]
pub struct I18n {
    locale: Locale,
    translations: &'static Value,
}

impl Default for I18n {
    fn default() -> Self {
        Self::new(Locale::En)
    }
}

impl I18n {
    pub fn new(locale: Locale) -> Self {
        Self {
            locale,
            translations: translations_for(locale),
        }
    }

    pub fn locale(&self) -> Locale {
        self.locale
    }

    pub fn set_locale(&mut self, locale: Locale) {
        self.locale = locale;
        self.translations = translations_for(locale);
    }

    pub fn is_rtl(&self) -> bool {
        self.locale.is_rtl()
    }

    pub fn t(&self, key: &str) -> String {
        self.tf(key, &[])
    }

    pub fn tf(&self, key: &str, vars: &[(&str, &str)]) -> String {
        let template =
            resolve_by_path(self.translations, key).or_else(|| resolve_by_path(english(), key));
        match template {
            Some(template) => format_template(template, vars),
            None => key.to_string(),
        }
    }
}

/// Detects the initial locale from a stored preference and the OS locale
/// tags (ordered by preference). The default is English.
pub fn detect_locale(stored: Option<&str>, system_tags: &[String]) -> Locale {
    if let Some(stored) = stored
        && let Some(locale) = Locale::parse_code(stored)
    {
        return locale;
    }
    system_tags
        .iter()
        .find_map(|tag| Locale::from_system_tag(tag))
        .unwrap_or(Locale::En)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_from_the_english_base() {
        let i18n = I18n::new(Locale::En);
        assert_eq!(i18n.t("controlPanel.microphone"), "Microphone");
        assert_eq!(i18n.t("missing.key"), "missing.key");
        assert_eq!(
            i18n.tf("header.updateBadge", &[("v", "2.1.0")]),
            "New version v2.1.0 available"
        );
    }

    #[test]
    fn loads_protuguese_bundle() {
        let i18n = I18n::new(Locale::PtBr);
        assert_eq!(i18n.t("controlPanel.micBridgeTitle"), "Ponte de Microfone");
        assert_eq!(
            i18n.tf("logs.newDeviceDiscovered", &[("device", "phone")]),
            "[SYSTEM] Novo dispositivo descoberto: phone"
        );
        assert_eq!(i18n.t("missing.key"), "missing.key");
    }

    fn flatten_leaves(
        value: &Value,
        prefix: &str,
        out: &mut std::collections::BTreeMap<String, String>,
    ) {
        if let Value::Object(map) = value {
            for (key, child) in map {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                if child.is_object() {
                    flatten_leaves(child, &path, out);
                } else if let Some(text) = child.as_str() {
                    out.insert(path, text.to_string());
                }
            }
        }
    }

    fn placeholders(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else { break };
            let key = &after[..end];
            if !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                out.push(key.to_string());
            }
            rest = &after[end + 1..];
        }
        out.sort();
        out
    }

    #[test]
    fn every_locale_covers_every_english_key() {
        let mut english_leaves = std::collections::BTreeMap::new();
        flatten_leaves(english(), "", &mut english_leaves);
        assert!(english_leaves.len() >= 500);

        for locale in Locale::ALL {
            // Check the raw JSON, not the deep-merged view, so a missing or
            // empty translation cannot hide behind the English fallback.
            let raw: Value = serde_json::from_str(locale_json(locale))
                .unwrap_or_else(|error| panic!("{} is invalid JSON: {error}", locale.code()));
            let mut leaves = std::collections::BTreeMap::new();
            flatten_leaves(&raw, "", &mut leaves);

            for (key, english_text) in &english_leaves {
                let localized = leaves
                    .get(key)
                    .unwrap_or_else(|| panic!("{} is missing {key}", locale.code()));
                assert!(
                    !localized.trim().is_empty(),
                    "{} has an empty {key}",
                    locale.code()
                );
                let open_isolates = localized
                    .chars()
                    .filter(|c| matches!(*c, '\u{2066}' | '\u{2067}' | '\u{2068}'))
                    .count();
                let close_isolates = localized.chars().filter(|c| *c == '\u{2069}').count();
                assert_eq!(
                    open_isolates,
                    close_isolates,
                    "{} has unbalanced bidi isolates in {key}",
                    locale.code()
                );
                assert_eq!(
                    placeholders(localized),
                    placeholders(english_text),
                    "{} changes placeholders in {key}",
                    locale.code()
                );
            }
            for key in leaves.keys() {
                assert!(
                    english_leaves.contains_key(key),
                    "{} has an extra key not in English: {key}",
                    locale.code()
                );
            }
        }
    }

    #[test]
    fn detects_locales_from_storage_and_system_tags() {
        assert_eq!(
            detect_locale(Some("pt-BR"), &["fr-FR".to_string()]),
            Locale::PtBr
        );
        assert_eq!(
            detect_locale(Some("neon"), &["fr-FR".to_string()]),
            Locale::Fr
        );
        assert_eq!(detect_locale(None, &["zh-HK".to_string()]), Locale::ZhTw);
        assert_eq!(detect_locale(None, &["zh-SG".to_string()]), Locale::ZhCn);
        assert_eq!(detect_locale(None, &["pt-PT".to_string()]), Locale::PtBr);
        assert_eq!(detect_locale(None, &["ar-EG".to_string()]), Locale::Ar);
        assert_eq!(detect_locale(None, &[]), Locale::En);
    }

    #[test]
    fn only_arabic_is_rtl() {
        assert!(Locale::Ar.is_rtl());
        assert!(!Locale::En.is_rtl());
        assert!(!Locale::ZhCn.is_rtl());
    }

    #[test]
    fn placeholders_keep_unknown_and_prototype_keys() {
        assert_eq!(
            format_template("a {x} b {missing} c {__proto__}", &[("x", "1")]),
            "a 1 b {missing} c {__proto__}"
        );
        assert_eq!(format_template("no vars {x}", &[]), "no vars {x}");
    }
}
