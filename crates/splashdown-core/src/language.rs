//! Language codes and names, shared by everything that deals in them:
//! the spoken language, translation, reading aloud, meetings.

/// The language of a tag, lowercase: "de-DE" → "de", "pt_BR" → "pt".
pub fn base(tag: &str) -> String {
    tag.split(['-', '_'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// The language a dictation is most likely in ("de"), and whether that's
/// clear enough to name it to a model.
pub fn spoken_in(text: &str) -> Option<(&'static str, bool)> {
    let info = crate::conversation::detector().detect(text)?;
    let sure = info.is_reliable() || info.confidence() >= crate::conversation::SURE;
    crate::aloud::code(info.lang()).map(|code| (code, sure))
}

/// The language a text is written in ("de"), when that's clear: a note, a
/// selection, a meeting's transcript, whose times and speakers ("You",
/// "Speaker 2") are the app's words and don't count.
pub fn written_in(text: &str) -> Option<&'static str> {
    let said: Vec<&str> = text
        .lines()
        .map(|line| crate::meeting::Turn::parse(line).map_or(line, |turn| turn.said))
        .collect();
    spoken_in(&said.join("\n"))
        .filter(|(_, sure)| *sure)
        .map(|(language, _)| language)
}

/// A language's English name, as prompts want it ("de" → "German"): the
/// languages Splashdown detects and offers.
pub fn english_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "en" => "English",
        "de" => "German",
        "fr" => "French",
        "es" => "Spanish",
        "it" => "Italian",
        "pt" => "Portuguese",
        "nl" => "Dutch",
        "sv" => "Swedish",
        "da" => "Danish",
        "nb" => "Norwegian",
        "fi" => "Finnish",
        "pl" => "Polish",
        "cs" => "Czech",
        "sk" => "Slovak",
        "hu" => "Hungarian",
        "ro" => "Romanian",
        "bg" => "Bulgarian",
        "hr" => "Croatian",
        "el" => "Greek",
        "tr" => "Turkish",
        "ru" => "Russian",
        "uk" => "Ukrainian",
        "he" => "Hebrew",
        "ar" => "Arabic",
        "hi" => "Hindi",
        "th" => "Thai",
        "vi" => "Vietnamese",
        "id" => "Indonesian",
        "ca" => "Catalan",
        "zh" => "Chinese",
        "ja" => "Japanese",
        "ko" => "Korean",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_comes_down_to_its_language() {
        assert_eq!(base("de-DE"), "de");
        assert_eq!(base("pt_BR"), "pt");
        assert_eq!(base("EN"), "en");
        assert_eq!(base(""), "");
        assert_eq!(english_name("nb"), Some("Norwegian"));
    }

    #[test]
    fn a_transcript_is_in_the_language_people_spoke() {
        let transcript = "**[0:00] Speaker 2:** Können wir den Start verschieben?\n\n**[0:05] You:** Ja, einverstanden.\n\n**[0:09] Speaker 2:** Gut, danke dir.";
        assert_eq!(written_in(transcript), Some("de"));
        assert_eq!(
            written_in("We decided to move the launch to the twelfth of March."),
            Some("en")
        );
        assert_eq!(written_in("OK"), None);
    }
}
