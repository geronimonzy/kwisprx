//! The language the user speaks, and the models to suggest for it.

use crate::{
    lang::tr,
    models::catalog::{GIGAAM, REFINER},
};

/// Several languages: the model finds out by itself which one it hears.
pub const SEVERAL: &str = "auto";

/// What the settings offer: the code, the name in the language itself and in English.
const LANGUAGES: [(&str, &str, &str); 24] = [
    ("en", "English", "English"),
    ("ru", "Русский", "Russian"),
    ("ar", "العربية", "Arabic"),
    ("cs", "Čeština", "Czech"),
    ("da", "Dansk", "Danish"),
    ("de", "Deutsch", "German"),
    ("el", "Ελληνικά", "Greek"),
    ("es", "Español", "Spanish"),
    ("fi", "Suomi", "Finnish"),
    ("fr", "Français", "French"),
    ("hi", "हिन्दी", "Hindi"),
    ("hu", "Magyar", "Hungarian"),
    ("it", "Italiano", "Italian"),
    ("ja", "日本語", "Japanese"),
    ("ko", "한국어", "Korean"),
    ("nl", "Nederlands", "Dutch"),
    ("pl", "Polski", "Polish"),
    ("pt", "Português", "Portuguese"),
    ("ro", "Română", "Romanian"),
    ("sv", "Svenska", "Swedish"),
    ("tr", "Türkçe", "Turkish"),
    ("uk", "Українська", "Ukrainian"),
    ("vi", "Tiếng Việt", "Vietnamese"),
    ("zh", "中文", "Chinese"),
];

const NEMOTRON: &str = "nemotron-3.5-asr-streaming-0.6b";
const PARAKEET: &str = "parakeet-tdt-0.6b-v3";
const WHISPER: &str = "whisper-large-v3-turbo";
const QWEN: &str = "Qwen3-ASR-1.7B";

/// Every choice of the settings: the code and its name.
pub fn choices() -> impl Iterator<Item = (&'static str, &'static str)> {
    let several = (SEVERAL, tr("Several languages", "Несколько языков"));
    let own = |&(code, own, _): &(&'static str, &'static str, _)| (code, own);
    (LANGUAGES[..2].iter().map(own))
        .chain([several])
        .chain(LANGUAGES[2..].iter().map(own))
}

/// The name of a language, or its code if it is not one of the list.
pub fn name(code: &str) -> &str {
    choices().find(|c| c.0 == code).map_or(code, |c| c.1)
}

/// Its name inside a text of the app.
pub fn title(code: &str) -> &str {
    match LANGUAGES.iter().find(|l| l.0 == code) {
        Some((_, own, english)) => tr(english, own),
        None => name(code),
    }
}

/// What a model is asked for: nothing if it has to find out by itself.
pub fn asked(code: &str) -> &str {
    if code == SEVERAL { "" } else { code }
}

/// The models to start with, the best first.
pub fn suggested(code: &str) -> [&'static str; 3] {
    match code {
        "ru" if speech_core::ONNX => [GIGAAM, REFINER, WHISPER],
        // The live GigaAM-v4 does not run here, and the full one shows nothing during speech.
        "ru" => [NEMOTRON, REFINER, WHISPER],
        "ja" | "ko" | "zh" | "vi" | "ar" | "hi" => [NEMOTRON, WHISPER, QWEN],
        // Parakeet does not know Turkish.
        "tr" => [NEMOTRON, WHISPER, QWEN],
        // Nemotron does not know Greek.
        "el" => [PARAKEET, WHISPER, QWEN],
        // On English speech the first two made about equally few mistakes on a processor, and
        // Nemotron shows the text at once; Whisper made fewer and needs a graphics card.
        _ => [NEMOTRON, PARAKEET, WHISPER],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::catalog::Catalog;

    #[test]
    fn every_language_has_three_models_that_know_it() {
        let catalog = Catalog::bundled();
        for (code, _) in choices() {
            for id in suggested(code) {
                let model = catalog.get(id).unwrap_or_else(|| panic!("no model {id}"));
                assert!(model.knows(code), "{id} does not know {code}");
            }
        }
    }

    #[test]
    fn the_first_model_shows_text_during_speech() {
        let catalog = Catalog::bundled();
        for code in ["en", "ru", SEVERAL] {
            assert!(catalog.get(suggested(code)[0]).unwrap().live, "{code}");
        }
    }

    #[test]
    fn languages_have_names_and_several_ask_for_nothing() {
        assert_eq!((name("de"), title("de")), ("Deutsch", "German"));
        assert_eq!(name(SEVERAL), "Several languages");
        assert_eq!(name("xx"), "xx");
        assert_eq!((asked(SEVERAL), asked("ru")), ("", "ru"));
    }
}
