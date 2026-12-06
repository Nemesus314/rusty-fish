//! The languages the fish suggests when one is entered. Pure, without network.
//!
//! Nemesus on 24 November 2026 (translated from German): "At the moment you
//! have to enter the languages by hand. That could cause errors. It would be
//! better if suggestions came up, depending on what I type. For example, I
//! type Ko and it is completed to Korean."
//!
//! The language of a table remains a free word: any other one still counts,
//! for instance a variant that is not listed here. The list only helps with
//! typing. It lives in the program and not in the window, because the program
//! ties something to these names: the fixed texts of the fish (German,
//! English, Russian) and the languages that ask for a level of politeness
//! (see [`crate::asks_for_a_level`]). Whoever types "Deutsch" is offered
//! "German", the word the fish knows.
//!
//! Named limits:
//! - The list is a selection, not a directory of all languages.
//! - The other names are the German one and, where I am sure, the one in the
//!   language itself. They only serve for finding.

use crate::asks_for_a_level;

/// A language as the fish suggests it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    /// The word that goes into the profile: the English name.
    pub name: &'static str,
    /// Other names under which someone looks for it while typing.
    pub also: &'static [&'static str],
}

impl Language {
    /// Does this language ask for a level of politeness? Then the fish takes
    /// the ordinary polite one, as long as nothing is entered about the reader.
    pub fn asks_for_a_level(&self) -> bool {
        asks_for_a_level(self.name)
    }
}

const fn lang(name: &'static str, also: &'static [&'static str]) -> Language {
    Language { name, also }
}

/// The suggestions, in the order in which they are offered: by the English
/// name.
pub const LANGUAGES: &[Language] = &[
    lang("Afrikaans", &[]),
    lang("Albanian", &["Albanisch", "Shqip"]),
    lang("Arabic", &["Arabisch", "العربية"]),
    lang("Armenian", &["Armenisch", "Հայերեն"]),
    lang("Balinese", &["Balinesisch"]),
    lang("Bengali", &["Bengalisch", "Bangla", "বাংলা"]),
    lang("Brazilian Portuguese", &["Brasilianisch", "Português do Brasil"]),
    lang("Bulgarian", &["Bulgarisch", "Български"]),
    lang("Burmese", &["Birmanisch", "Myanmar", "မြန်မာ"]),
    lang("Cantonese", &["Kantonesisch", "廣東話", "粵語"]),
    lang("Catalan", &["Katalanisch", "Català"]),
    lang("Croatian", &["Kroatisch", "Hrvatski"]),
    lang("Czech", &["Tschechisch", "Čeština"]),
    lang("Danish", &["Dänisch", "Dansk"]),
    lang("Dutch", &["Niederländisch", "Holländisch", "Nederlands"]),
    lang("English", &["Englisch"]),
    lang("Esperanto", &[]),
    lang("Estonian", &["Estnisch", "Eesti"]),
    lang("European Portuguese", &["Português de Portugal"]),
    lang("Finnish", &["Finnisch", "Suomi"]),
    lang("French", &["Französisch", "Français"]),
    lang("Georgian", &["Georgisch", "ქართული"]),
    lang("German", &["Deutsch"]),
    lang("Greek", &["Griechisch", "Ελληνικά"]),
    lang("Gujarati", &["ગુજરાતી"]),
    lang("Hebrew", &["Hebräisch", "עברית"]),
    lang("Hindi", &["हिन्दी"]),
    lang("Hungarian", &["Ungarisch", "Magyar"]),
    lang("Icelandic", &["Isländisch", "Íslenska"]),
    lang("Indonesian", &["Indonesisch", "Bahasa Indonesia"]),
    lang("Italian", &["Italienisch", "Italiano"]),
    lang("Japanese", &["Japanisch", "日本語"]),
    lang("Javanese", &["Javanisch", "Basa Jawa"]),
    lang("Kannada", &["ಕನ್ನಡ"]),
    lang("Kazakh", &["Kasachisch", "Қазақша"]),
    lang("Khmer", &["Kambodschanisch", "Cambodian", "ខ្មែរ"]),
    lang("Korean", &["Koreanisch", "한국어"]),
    lang("Lao", &["Laotisch", "Laotian", "ລາວ"]),
    lang("Latvian", &["Lettisch", "Latviešu"]),
    lang("Lithuanian", &["Litauisch", "Lietuvių"]),
    lang("Malay", &["Malaiisch", "Bahasa Melayu"]),
    lang("Malayalam", &["മലയാളം"]),
    lang("Mandarin", &["Chinesisch", "Chinese", "Hochchinesisch", "中文", "普通话"]),
    lang("Marathi", &["मराठी"]),
    lang("Mongolian", &["Mongolisch", "Монгол"]),
    lang("Nepali", &["Nepalesisch", "नेपाली"]),
    lang("Norwegian", &["Norwegisch", "Norsk"]),
    lang("Persian", &["Persisch", "Farsi", "فارسی"]),
    lang("Polish", &["Polnisch", "Polski"]),
    lang("Portuguese", &["Portugiesisch", "Português"]),
    lang("Punjabi", &["Pandschabi", "Panjabi", "ਪੰਜਾਬੀ"]),
    lang("Romanian", &["Rumänisch", "Română"]),
    lang("Russian", &["Russisch", "Русский"]),
    lang("Serbian", &["Serbisch", "Српски"]),
    lang("Simplified Chinese", &["Vereinfachtes Chinesisch", "简体中文"]),
    lang("Sinhala", &["Singhalesisch", "Sinhalese", "සිංහල"]),
    lang("Slovak", &["Slowakisch", "Slovenčina"]),
    lang("Slovenian", &["Slowenisch", "Slovenščina"]),
    lang("Spanish", &["Spanisch", "Español"]),
    lang("Sundanese", &["Sundanesisch", "Basa Sunda"]),
    lang("Swahili", &["Suaheli", "Kiswahili"]),
    lang("Swedish", &["Schwedisch", "Svenska"]),
    lang("Tagalog", &["Filipino", "Philippinisch"]),
    lang("Tamil", &["Tamilisch", "தமிழ்"]),
    lang("Telugu", &["తెలుగు"]),
    lang("Thai", &["Thailändisch", "ไทย"]),
    lang("Tibetan", &["Tibetisch", "བོད་སྐད"]),
    lang("Traditional Chinese (Taiwan)", &["Traditionelles Chinesisch", "Taiwanesisch", "繁體中文"]),
    lang("Turkish", &["Türkisch", "Türkçe"]),
    lang("Ukrainian", &["Ukrainisch", "Українська"]),
    lang("Urdu", &["اردو"]),
    lang("Vietnamese", &["Vietnamesisch", "Tiếng Việt"]),
];
