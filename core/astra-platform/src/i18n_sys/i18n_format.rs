//! CLDR-inspired plural rules, locale-aware number/currency/date formatting, and RTL mirroring.

use crate::i18n::{LayoutDirection, Locale, ResourceKey, StringCatalog};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// CLDR plural category for cardinal numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PluralCategory {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

/// Resolves the cardinal [`PluralCategory`] for `count` in `locale`.
#[must_use]
pub fn plural_category(locale: &Locale, count: u64) -> PluralCategory {
    let mod10 = count % 10;
    let mod100 = count % 100;
    match locale.language.as_str() {
        "ja" | "zh" | "ko" | "vi" | "th" | "id" | "ms" => PluralCategory::Other,
        "fr" | "pt" | "hi" => {
            if count <= 1 {
                PluralCategory::One
            } else {
                PluralCategory::Other
            }
        }
        "ar" => match count {
            0 => PluralCategory::Zero,
            1 => PluralCategory::One,
            2 => PluralCategory::Two,
            _ if (3..=10).contains(&mod100) => PluralCategory::Few,
            _ if (11..=99).contains(&mod100) => PluralCategory::Many,
            _ => PluralCategory::Other,
        },
        "ru" | "uk" | "be" | "sr" | "hr" => {
            if mod10 == 1 && mod100 != 11 {
                PluralCategory::One
            } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                PluralCategory::Few
            } else {
                PluralCategory::Many
            }
        }
        "pl" => {
            if count == 1 {
                PluralCategory::One
            } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                PluralCategory::Few
            } else {
                PluralCategory::Many
            }
        }
        _ => {
            if count == 1 {
                PluralCategory::One
            } else {
                PluralCategory::Other
            }
        }
    }
}

/// Pluralized message templates keyed by [`PluralCategory`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluralForms {
    pub forms: HashMap<PluralCategory, String>,
}

impl PluralForms {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with(mut self, category: PluralCategory, template: impl Into<String>) -> Self {
        self.forms.insert(category, template.into());
        self
    }

    /// Selects the template for `count` in `locale` (falling back to `Other`),
    /// replacing `{count}` with the formatted integer.
    #[must_use]
    pub fn format(&self, locale: &Locale, count: u64) -> Option<String> {
        let cat = plural_category(locale, count);
        let tpl = self
            .forms
            .get(&cat)
            .or_else(|| self.forms.get(&PluralCategory::Other))?;
        let count_str = format_integer_grouped(count, locale);
        Some(tpl.replace("{count}", &count_str))
    }
}

/// Number formatting configuration for [`format_number`] and [`format_currency`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberFormatOptions {
    pub decimals: usize,
    pub grouping: bool,
}

impl Default for NumberFormatOptions {
    fn default() -> Self {
        Self {
            decimals: 2,
            grouping: true,
        }
    }
}

fn number_separators(locale: &Locale) -> (&'static str, &'static str) {
    match locale.language.as_str() {
        "de" | "es" | "it" | "nl" | "pt" | "tr" | "da" | "nb" | "no" | "sv" => (".", ","),
        "fr" | "ru" | "uk" | "pl" | "cs" | "sk" | "fi" => ("\u{00A0}", ","),
        _ => (",", "."),
    }
}

fn format_integer_grouped(value: u64, locale: &Locale) -> String {
    let (group_sep, _) = number_separators(locale);
    let digits = value.to_string();
    group_digits(&digits, group_sep)
}

fn group_digits(digits: &str, sep: &str) -> String {
    let len = digits.len();
    if len <= 3 {
        return digits.to_string();
    }
    let mut out = String::with_capacity(len + len / 3 * sep.len());
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(ch);
    }
    out
}

/// Formats a floating-point number using locale-appropriate grouping and decimal separators.
#[must_use]
pub fn format_number(locale: &Locale, value: f64, opts: NumberFormatOptions) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let (group_sep, dec_sep) = number_separators(locale);
    let neg = value.is_sign_negative() && value != 0.0;
    let abs = value.abs();
    let formatted = format!("{abs:.*}", opts.decimals);
    let (int_part, frac_part) = match formatted.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (formatted.as_str(), None),
    };
    let grouped = if opts.grouping {
        group_digits(int_part, group_sep)
    } else {
        int_part.to_string()
    };
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(&grouped);
    if let Some(frac) = frac_part {
        if !frac.is_empty() {
            out.push_str(dec_sep);
            out.push_str(frac);
        }
    }
    out
}

/// Formats a currency amount using `symbol` and locale placement rules.
#[must_use]
pub fn format_currency(locale: &Locale, amount: f64, symbol: &str) -> String {
    let num = format_number(
        locale,
        amount.abs(),
        NumberFormatOptions {
            decimals: 2,
            grouping: true,
        },
    );
    let prefix_neg = if amount < 0.0 { "-" } else { "" };
    match locale.language.as_str() {
        "de" | "fr" | "ru" | "uk" | "pl" | "sv" | "fi" => {
            format!("{prefix_neg}{num}\u{00A0}{symbol}")
        }
        _ => format!("{prefix_neg}{symbol}{num}"),
    }
}

/// Formats a ratio (`0.425` → `"42.5%"`) using locale decimal formatting.
#[must_use]
pub fn format_percent(locale: &Locale, ratio: f64, decimals: usize) -> String {
    let num = format_number(
        locale,
        ratio * 100.0,
        NumberFormatOptions {
            decimals,
            grouping: true,
        },
    );
    match locale.language.as_str() {
        "fr" | "de" | "ru" => format!("{num}\u{00A0}%"),
        _ => format!("{num}%"),
    }
}

/// Date presentation style for [`format_date`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DateStyle {
    #[default]
    Short,
    Medium,
    Long,
}

/// Formats a Gregorian calendar date according to locale ordering conventions.
#[must_use]
pub fn format_date(locale: &Locale, year: i32, month: u8, day: u8, style: DateStyle) -> String {
    let m = month.clamp(1, 12);
    let d = day.clamp(1, 31);
    match style {
        DateStyle::Short => match (locale.language.as_str(), locale.region.as_deref()) {
            ("en", Some("US")) => format!("{m:02}/{d:02}/{year:04}"),
            ("de", _) | ("ru", _) | ("pl", _) => format!("{d:02}.{m:02}.{year:04}"),
            ("ja", _) | ("zh", _) | ("ko", _) => format!("{year:04}-{m:02}-{d:02}"),
            _ => format!("{d:02}/{m:02}/{year:04}"),
        },
        DateStyle::Medium => {
            const MONTHS_SHORT: [&str; 12] = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ];
            let mon = MONTHS_SHORT[(m - 1) as usize];
            match (locale.language.as_str(), locale.region.as_deref()) {
                ("ja", _) | ("zh", _) | ("ko", _) => format!("{year:04}-{m:02}-{d:02}"),
                ("en", Some("US")) => format!("{mon} {d}, {year:04}"),
                _ => format!("{d} {mon} {year:04}"),
            }
        }
        DateStyle::Long => format!("{year:04}-{m:02}-{d:02}"),
    }
}

impl LayoutDirection {
    /// Mirrors a child rectangle's `x` coordinate within a container of `container_width` when RTL.
    #[must_use]
    pub fn mirror_x(
        self,
        container_x: f32,
        container_width: f32,
        item_x: f32,
        item_width: f32,
    ) -> f32 {
        match self {
            Self::Ltr => item_x,
            Self::Rtl => container_x + container_width - (item_x - container_x) - item_width,
        }
    }
}

impl Locale {
    /// Detects the active OS locale from standard POSIX environment variables,
    /// falling back to `en-US` when unset or unparseable.
    #[must_use]
    pub fn system() -> Self {
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(raw) = std::env::var(var) {
                let tag = raw.split('.').next().unwrap_or(&raw).trim();
                if tag != "C" && tag != "POSIX" {
                    if let Some(loc) = Self::parse(tag) {
                        return loc;
                    }
                }
            }
        }
        Self::new("en", Some("US"))
    }
}

impl StringCatalog {
    /// Parses a flat JSON object (`{"key": "value"}`) into resource-key entries.
    pub fn parse_json_locale(json: &str) -> Result<HashMap<ResourceKey, String>, String> {
        let map: HashMap<String, String> =
            serde_json::from_str(json).map_err(|e| format!("invalid locale JSON: {e}"))?;
        Ok(map
            .into_iter()
            .map(|(k, v)| (ResourceKey::new(k), v))
            .collect())
    }

    /// Imports key-value entries for `locale` from a flat JSON object (`{"key": "value"}`).
    pub fn load_json_locale(&mut self, locale: Locale, json: &str) -> Result<usize, String> {
        let parsed = Self::parse_json_locale(json)?;
        let count = parsed.len();
        for (k, v) in parsed {
            self.insert(locale.clone(), k, v);
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plural_rules_cover_english_arabic_russian_and_cjk() {
        let en = Locale::parse("en").unwrap();
        assert_eq!(plural_category(&en, 0), PluralCategory::Other);
        assert_eq!(plural_category(&en, 1), PluralCategory::One);
        assert_eq!(plural_category(&en, 2), PluralCategory::Other);

        let ar = Locale::parse("ar").unwrap();
        assert_eq!(plural_category(&ar, 0), PluralCategory::Zero);
        assert_eq!(plural_category(&ar, 1), PluralCategory::One);
        assert_eq!(plural_category(&ar, 2), PluralCategory::Two);
        assert_eq!(plural_category(&ar, 5), PluralCategory::Few);
        assert_eq!(plural_category(&ar, 15), PluralCategory::Many);
        assert_eq!(plural_category(&ar, 100), PluralCategory::Other);

        let ru = Locale::parse("ru").unwrap();
        assert_eq!(plural_category(&ru, 21), PluralCategory::One);
        assert_eq!(plural_category(&ru, 22), PluralCategory::Few);
        assert_eq!(plural_category(&ru, 11), PluralCategory::Many);

        let ja = Locale::parse("ja").unwrap();
        assert_eq!(plural_category(&ja, 1), PluralCategory::Other);

        let forms = PluralForms::new()
            .with(PluralCategory::One, "{count} file")
            .with(PluralCategory::Other, "{count} files");
        assert_eq!(forms.format(&en, 1).as_deref(), Some("1 file"));
        assert_eq!(forms.format(&en, 1234).as_deref(), Some("1,234 files"));
    }

    #[test]
    fn number_currency_percent_and_date_formatting_respect_locale() {
        let en_us = Locale::parse("en-US").unwrap();
        let en_sg = Locale::parse("en-SG").unwrap();
        let de = Locale::parse("de-DE").unwrap();
        let ja = Locale::parse("ja-JP").unwrap();

        assert_eq!(
            format_number(&en_us, 12345.67, NumberFormatOptions::default()),
            "12,345.67"
        );
        assert_eq!(
            format_number(&de, 12345.67, NumberFormatOptions::default()),
            "12.345,67"
        );
        assert_eq!(format_currency(&en_us, 42.5, "$"), "$42.50");
        assert_eq!(format_currency(&de, 42.5, "€"), "42,50\u{00A0}€");
        assert_eq!(format_percent(&en_us, 0.425, 1), "42.5%");
        assert_eq!(
            format_date(&en_us, 2026, 12, 21, DateStyle::Short),
            "12/21/2026"
        );
        assert_eq!(
            format_date(&en_sg, 2026, 12, 21, DateStyle::Short),
            "21/12/2026"
        );
        assert_eq!(
            format_date(&de, 2026, 12, 21, DateStyle::Short),
            "21.12.2026"
        );
        assert_eq!(
            format_date(&ja, 2026, 12, 21, DateStyle::Short),
            "2026-12-21"
        );
    }

    #[test]
    fn rtl_mirror_and_json_catalog_import_work() {
        assert_eq!(LayoutDirection::Ltr.mirror_x(0.0, 200.0, 10.0, 40.0), 10.0);
        assert_eq!(LayoutDirection::Rtl.mirror_x(0.0, 200.0, 10.0, 40.0), 150.0);

        let en = Locale::parse("en").unwrap();
        let ms = Locale::parse("ms-SG").unwrap();
        let mut catalog = StringCatalog::new(en);
        let n = catalog
            .load_json_locale(ms.clone(), r#"{"save": "Simpan", "open": "Buka"}"#)
            .expect("valid json");
        assert_eq!(n, 2);
        assert_eq!(
            catalog.lookup(&ms, &ResourceKey::new("save")),
            Some("Simpan")
        );
    }
}
