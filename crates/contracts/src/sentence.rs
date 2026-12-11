//! Where a sentence ends, for every splitter that breaks aired text at
//! sentence ends: caption parts, narration sentence length, the ticker's
//! pieces and the renderer's item pages. A stop after an abbreviation
//! ("U.S.", "e.g.", "Inc.") is not a sentence end, so "the deadline for
//! U.S. federal agencies" stays one caption and one clip (owner review,
//! docs/08 "Broadcast wording").

/// Abbreviations that end in a stop but not a sentence, lower case.
const ABBREVIATIONS: [&str; 14] = [
    "e.g.", "i.e.", "etc.", "inc.", "ltd.", "corp.", "co.", "vs.", "no.", "st.", "mr.", "mrs.",
    "ms.", "dr.",
];

/// Initials with a stop after each letter: "U.S.", "U.K.", "U.S.A.".
fn initials(word: &str) -> bool {
    let chars: Vec<char> = word.chars().collect();
    chars.len() >= 4
        && chars.len().is_multiple_of(2)
        && chars
            .chunks(2)
            .all(|pair| pair[0].is_alphabetic() && pair[1] == '.')
}

/// Whether `word`, a whitespace-separated token, ends a sentence: it ends
/// in `.`, `?` or `!` and is not an abbreviation.
#[must_use]
pub fn ends_sentence(word: &str) -> bool {
    if !word.ends_with(['.', '?', '!']) {
        return false;
    }
    let bare = word.trim_start_matches(['(', '"', '\u{201c}', '\'']);
    let lower = bare.to_lowercase();
    !(initials(bare) || ABBREVIATIONS.contains(&lower.as_str()))
}

#[cfg(test)]
mod tests {
    use super::ends_sentence;

    #[test]
    fn abbreviations_and_initials_do_not_end_a_sentence() {
        for word in [
            "U.S.", "U.K.", "U.S.A.", "e.g.", "i.e.", "etc.", "Inc.", "(U.S.",
        ] {
            assert!(!ends_sentence(word), "{word}");
        }
        for word in ["it.", "agencies.", "now?", "Stop!", "10.", "US.", "A."] {
            assert!(ends_sentence(word), "{word}");
        }
        for word in ["4.2.1", "example.com", "word", "colon:"] {
            assert!(!ends_sentence(word), "{word}");
        }
    }
}
