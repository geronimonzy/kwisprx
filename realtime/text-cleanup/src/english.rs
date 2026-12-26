//! The English rules: sounds of hesitation, "you know" between commas, and obscene words. As in
//! the Russian ones, precision comes first: "ER", "uh-oh" and "Do you know" stay.

use crate::text::Token;

const HESITATIONS: &[&str] = &[
    "um", "umm", "ummm", "uh", "uhh", "uhhh", "uhm", "erm", "er", "hmm", "hmmm", "ah", "ahh",
];

/// Beginnings of obscene words.
const STEMS: &[&str] = &[
    "fuck",
    "motherfuck",
    "clusterfuck",
    "shit",
    "bullshit",
    "horseshit",
    "dipshit",
    "bitch",
    "cunt",
    "asshole",
    "arsehole",
    "dickhead",
    "cocksuck",
    "wanker",
];

/// Ordinary words that begin like one.
const ALLOW: &[&str] = &["shitake", "shittah", "shittim"];

fn folded(token: &Token) -> String {
    token.core.to_lowercase().replace('’', "'")
}

fn pause(token: &Token) -> bool {
    token.trail.contains([',', ';', ':', '—', '–'])
}

/// How many words from `i` on are fillers.
pub(crate) fn fillers(tokens: &[Token], i: usize) -> usize {
    let token = &tokens[i];
    // A quoted or bracketed word is being mentioned.
    if !token.lead.is_empty() || token.core.is_empty() {
        return 0;
    }
    let word = folded(token);
    let shouted = token.core.chars().count() > 1 && token.core.chars().all(char::is_uppercase);
    if HESITATIONS.contains(&word.as_str()) && !shouted {
        let next = tokens.get(i + 1).map(folded).unwrap_or_default();
        let sound = word.starts_with("uh") && ["oh", "huh"].contains(&next.as_str());
        // "Ah" on its own is an answer; "ah, yes" and "well, ah" are not worth guessing at.
        let certain = !word.starts_with("ah") || i > 0 && pause(&tokens[i - 1]) && pause(token);
        return usize::from(!sound && certain && !token.trail.contains(['!', '?']));
    }
    let you_know = word == "you"
        && token.trail.is_empty()
        && tokens
            .get(i + 1)
            .is_some_and(|next| folded(next) == "know" && next.trail == ",")
        && i > 0
        && tokens[i - 1].trail.ends_with(',');
    if you_know {
        2
    } else {
        0
    }
}

pub(crate) fn is_profane(word: &str) -> bool {
    let word = word.to_lowercase();
    word.split('-').any(|part| {
        STEMS.iter().any(|stem| part.starts_with(stem))
            && !ALLOW.iter().any(|allowed| part.starts_with(allowed))
    })
}

#[cfg(test)]
mod tests {
    use crate::{clean, Config, ProfanityMode};

    fn spoken(text: &str) -> String {
        clean(
            text,
            &Config {
                fillers: true,
                profanity: None,
            },
        )
    }

    #[test]
    fn hesitation_goes_and_the_sentence_is_repaired() {
        for (said, written) in [
            (
                "Um, send the report by Friday.",
                "Send the report by Friday.",
            ),
            (
                "Send the, uh, report by Friday.",
                "Send the report by Friday.",
            ),
            ("I think um we should go.", "I think we should go."),
            ("It was, you know, fine.", "It was fine."),
            ("Uh, um, hello.", "Hello."),
        ] {
            assert_eq!(spoken(said), written);
        }
    }

    #[test]
    fn words_that_only_look_like_it_stay() {
        for text in [
            "She works in the ER.",
            "Uh oh, it broke.",
            "Do you know, by any chance?",
            "As you know, it works.",
            "You know him.",
            "The word \"um\" is short.",
            "Ah, yes.",
            "The umbrella is under the hummus.",
        ] {
            assert_eq!(spoken(text), text);
        }
    }

    #[test]
    fn swearing_is_removed_or_masked() {
        let with = |mode| Config {
            fillers: false,
            profanity: Some(mode),
        };
        let text = "Send the shitty report.";
        assert_eq!(
            clean(text, &with(ProfanityMode::Remove)),
            "Send the report."
        );
        assert_eq!(
            clean(text, &with(ProfanityMode::Mask)),
            "Send the s***** report."
        );
        for ordinary in [
            "Scunthorpe",
            "shiitake",
            "Shitake",
            "Dickens",
            "assess",
            "cockpit",
        ] {
            assert!(!crate::is_profane(ordinary), "{ordinary}");
        }
    }
}
