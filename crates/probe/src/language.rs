//! ISO 639 language codes and their English names, for the language of caption and audio tracks.

/// What a track's language tag says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Language {
    /// A code in the table, as the file wrote it, and its English name.
    Named { code: String, name: &'static str },
    /// No tag, an empty tag or `und`.
    Undefined,
    /// A code that is not in the table, as the file wrote it.
    UnknownCode(String),
}

/// 639-2/T code, 639-2/B code where it differs, 639-1 code, English name. `zxx` and `mul` are
/// real values, so they are here; `und` is not.
const TABLE: &[(&str, &str, &str, &str)] = &[
    ("afr", "", "af", "Afrikaans"),
    ("amh", "", "am", "Amharic"),
    ("ara", "", "ar", "Arabic"),
    ("asm", "", "as", "Assamese"),
    ("aze", "", "az", "Azerbaijani"),
    ("bel", "", "be", "Belarusian"),
    ("ben", "", "bn", "Bengali"),
    ("bod", "tib", "bo", "Tibetan"),
    ("bos", "", "bs", "Bosnian"),
    ("bul", "", "bg", "Bulgarian"),
    ("cat", "", "ca", "Catalan"),
    ("ces", "cze", "cs", "Czech"),
    ("cmn", "", "", "Mandarin Chinese"),
    ("cym", "wel", "cy", "Welsh"),
    ("dan", "", "da", "Danish"),
    ("deu", "ger", "de", "German"),
    ("ell", "gre", "el", "Greek"),
    ("eng", "", "en", "English"),
    ("est", "", "et", "Estonian"),
    ("eus", "baq", "eu", "Basque"),
    ("fas", "per", "fa", "Persian"),
    ("fil", "", "", "Filipino"),
    ("fin", "", "fi", "Finnish"),
    ("fra", "fre", "fr", "French"),
    ("gle", "", "ga", "Irish"),
    ("glg", "", "gl", "Galician"),
    ("guj", "", "gu", "Gujarati"),
    ("hau", "", "ha", "Hausa"),
    ("heb", "", "he", "Hebrew"),
    ("hin", "", "hi", "Hindi"),
    ("hrv", "", "hr", "Croatian"),
    ("hun", "", "hu", "Hungarian"),
    ("hye", "arm", "hy", "Armenian"),
    ("ind", "", "id", "Indonesian"),
    ("isl", "ice", "is", "Icelandic"),
    ("ita", "", "it", "Italian"),
    ("jpn", "", "ja", "Japanese"),
    ("kat", "geo", "ka", "Georgian"),
    ("kaz", "", "kk", "Kazakh"),
    ("khm", "", "km", "Khmer"),
    ("kan", "", "kn", "Kannada"),
    ("kor", "", "ko", "Korean"),
    ("kur", "", "ku", "Kurdish"),
    ("lao", "", "lo", "Lao"),
    ("lat", "", "la", "Latin"),
    ("lav", "", "lv", "Latvian"),
    ("lit", "", "lt", "Lithuanian"),
    ("ltz", "", "lb", "Luxembourgish"),
    ("mal", "", "ml", "Malayalam"),
    ("mar", "", "mr", "Marathi"),
    ("mkd", "mac", "mk", "Macedonian"),
    ("mlt", "", "mt", "Maltese"),
    ("mon", "", "mn", "Mongolian"),
    ("mri", "mao", "mi", "Maori"),
    ("msa", "may", "ms", "Malay"),
    ("mul", "", "", "Multiple languages"),
    ("mya", "bur", "my", "Burmese"),
    ("nep", "", "ne", "Nepali"),
    ("nld", "dut", "nl", "Dutch"),
    ("nno", "", "nn", "Norwegian Nynorsk"),
    ("nob", "", "nb", "Norwegian Bokmal"),
    ("nor", "", "no", "Norwegian"),
    ("pan", "", "pa", "Punjabi"),
    ("pol", "", "pl", "Polish"),
    ("por", "", "pt", "Portuguese"),
    ("pus", "", "ps", "Pashto"),
    ("ron", "rum", "ro", "Romanian"),
    ("rus", "", "ru", "Russian"),
    ("sin", "", "si", "Sinhala"),
    ("slk", "slo", "sk", "Slovak"),
    ("slv", "", "sl", "Slovenian"),
    ("som", "", "so", "Somali"),
    ("spa", "", "es", "Spanish"),
    ("sqi", "alb", "sq", "Albanian"),
    ("srp", "", "sr", "Serbian"),
    ("swa", "", "sw", "Swahili"),
    ("swe", "", "sv", "Swedish"),
    ("tam", "", "ta", "Tamil"),
    ("tel", "", "te", "Telugu"),
    ("tgl", "", "tl", "Tagalog"),
    ("tha", "", "th", "Thai"),
    ("tur", "", "tr", "Turkish"),
    ("ukr", "", "uk", "Ukrainian"),
    ("urd", "", "ur", "Urdu"),
    ("uzb", "", "uz", "Uzbek"),
    ("vie", "", "vi", "Vietnamese"),
    ("xho", "", "xh", "Xhosa"),
    ("yid", "", "yi", "Yiddish"),
    ("yor", "", "yo", "Yoruba"),
    ("yue", "", "", "Cantonese"),
    ("zho", "chi", "zh", "Chinese"),
    ("zul", "", "zu", "Zulu"),
    ("zxx", "", "", "No linguistic content"),
];

/// The English name of a 639-2 (T or B) or 639-1 code, ignoring case.
pub fn language_name(code: &str) -> Option<&'static str> {
    let c = code.to_ascii_lowercase();
    TABLE
        .iter()
        .find(|(t, b, one, _)| {
            *t == c || (!b.is_empty() && *b == c) || (!one.is_empty() && *one == c)
        })
        .map(|(_, _, _, name)| *name)
}

/// Reads a language tag: a 639-2 or 639-1 code, with or without a region (`en-US`, `pt_BR`).
pub fn language(tag: Option<&str>) -> Language {
    let Some(raw) = tag.map(str::trim).filter(|t| !t.is_empty()) else {
        return Language::Undefined;
    };
    if raw.eq_ignore_ascii_case("und") {
        return Language::Undefined;
    }
    let base = raw.split(['-', '_']).next().unwrap_or(raw);
    match language_name(base) {
        Some(name) => Language::Named {
            code: raw.to_owned(),
            name,
        },
        None => Language::UnknownCode(raw.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_is_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for (t, b, one, _) in TABLE {
            for c in [t, b, one].into_iter().filter(|c| !c.is_empty()) {
                assert!(seen.insert(*c), "{c} twice");
            }
        }
    }
}
