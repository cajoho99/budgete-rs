//! Minimal English / Swedish UI translation.
//!
//! The active language lives in a `Signal<Lang>` context provided by the app
//! root. Components read it with [`use_lang`] and pick a string with
//! [`Lang::t`], keeping each English/Swedish pair side by side at the call
//! site:
//!
//! ```ignore
//! let l = use_lang();
//! rsx! { h1 { {l.t("Upload", "Ladda upp")} } }
//! ```

use dioxus::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Sv,
}

impl Lang {
    /// Parse a cookie / attribute value. Anything but `"sv"` is English.
    pub fn from_code(code: &str) -> Self {
        if code.trim() == "sv" {
            Lang::Sv
        } else {
            Lang::En
        }
    }

    /// The BCP 47 code used for the cookie and `<html lang>`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Sv => "sv",
        }
    }

    pub fn is_sv(self) -> bool {
        self == Lang::Sv
    }

    /// Pick the string for this language.
    pub fn t(self, en: &'static str, sv: &'static str) -> &'static str {
        match self {
            Lang::En => en,
            Lang::Sv => sv,
        }
    }

    /// Like [`Lang::t`] but for owned/formatted strings.
    pub fn s(self, en: String, sv: String) -> String {
        match self {
            Lang::En => en,
            Lang::Sv => sv,
        }
    }

    /// Full month name, 1-based.
    pub fn month_name(self, month: u32) -> &'static str {
        const EN: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        const SV: [&str; 12] = [
            "januari",
            "februari",
            "mars",
            "april",
            "maj",
            "juni",
            "juli",
            "augusti",
            "september",
            "oktober",
            "november",
            "december",
        ];
        let i = (month.clamp(1, 12) - 1) as usize;
        match self {
            Lang::En => EN[i],
            Lang::Sv => SV[i],
        }
    }
}

/// Current UI language. Falls back to English when no provider exists (tests).
pub fn use_lang() -> Lang {
    try_use_context::<Signal<Lang>>()
        .map(|s| s())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_codes() {
        assert_eq!(Lang::from_code("sv"), Lang::Sv);
        assert_eq!(Lang::from_code("en"), Lang::En);
        assert_eq!(Lang::from_code("de"), Lang::En);
        assert_eq!(Lang::Sv.code(), "sv");
    }

    #[test]
    fn picks_strings_and_months() {
        assert_eq!(Lang::Sv.t("Upload", "Ladda upp"), "Ladda upp");
        assert_eq!(Lang::En.t("Upload", "Ladda upp"), "Upload");
        assert_eq!(Lang::Sv.month_name(12), "december");
        assert_eq!(Lang::En.month_name(1), "January");
    }
}
