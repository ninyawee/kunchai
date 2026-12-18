//! A stand-in engine with a dozen words, for tests of everything that is not ranking: the
//! session, the C ABI, the fcitx5 addon, the command line. It knows each word under exactly
//! one spelling and splits a buffer greedily, longest spelling first. A tone digit `0` to `4`
//! after a spelling goes with its word and changes nothing else: the toy knows no tones.

use crate::convert::{Candidate, CandidateWord, Conversion, Convert, LeftContext};
use crate::prelude::*;

const WORDS: &[(&str, &[&str])] = &[
    ("kon", &["คน", "ก้น", "ค้น"]),
    ("narak", &["น่ารัก"]),
    ("krai", &["ใคร", "ไกล"]),
    ("kin", &["กิน"]),
    ("kai", &["ไก่", "ไข่"]),
    ("kun", &["คุณ"]),
    ("mae", &["แม่"]),
    ("chop", &["ชอบ"]),
    ("pai", &["ไป"]),
    ("nai", &["ไหน", "ใน"]),
    ("mai", &["ไม่", "ไหม", "ใหม่"]),
    ("dee", &["ดี"]),
];

/// See the module note. `learned` counts calls to `learn`, so a test can see them.
#[derive(Default, Debug)]
pub struct ToyEngine {
    pub learned: Vec<(String, String)>,
}

impl ToyEngine {
    pub fn new() -> ToyEngine {
        ToyEngine::default()
    }

    fn longest_at(latin: &str, at: usize) -> Option<(usize, &'static [&'static str])> {
        WORDS
            .iter()
            .filter(|(spelling, _)| latin[at..].starts_with(spelling))
            .max_by_key(|(spelling, _)| spelling.len())
            .map(|(spelling, thai)| {
                let end = at + spelling.len();
                let tone = matches!(latin.as_bytes().get(end), Some(b'0'..=b'4'));
                (spelling.len() + usize::from(tone), *thai)
            })
    }
}

impl Convert for ToyEngine {
    fn convert(&self, latin: &str, _left: &LeftContext) -> Conversion {
        let lower = latin.to_ascii_lowercase();
        let mut conversion = Conversion::default();

        // One full reading: greedy longest match from the left, first Thai of each word.
        let mut words = Vec::new();
        let mut at = 0;
        while at < lower.len() {
            match Self::longest_at(&lower, at) {
                Some((len, thai)) => {
                    words.push(CandidateWord {
                        text: thai[0].to_string(),
                        latin: at..at + len,
                    });
                    at += len;
                }
                None => break,
            }
        }
        let whole = at == lower.len() && !words.is_empty();
        if whole {
            conversion.full.push(Candidate {
                text: words.iter().map(|w| w.text.as_str()).collect(),
                latin_len: lower.len(),
                words: words.clone(),
                cost: 0.0,
            });
        }

        // Prefix readings: every Thai word for the first spelling.
        if let Some((len, thai)) = Self::longest_at(&lower, 0) {
            for (rank, text) in thai.iter().enumerate() {
                let candidate = Candidate {
                    text: text.to_string(),
                    latin_len: len,
                    words: vec![CandidateWord {
                        text: text.to_string(),
                        latin: 0..len,
                    }],
                    cost: rank as f32,
                };
                if len == lower.len() {
                    if !conversion.full.iter().any(|c| c.text == candidate.text) {
                        conversion.full.push(candidate);
                    }
                } else {
                    conversion.prefix.push(candidate);
                }
            }
        }
        conversion
    }

    fn learn(
        &mut self,
        latin: &str,
        _left: &LeftContext,
        picked: &Candidate,
        _over: Option<&Candidate>,
    ) {
        self.learned.push((latin.to_string(), picked.text.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_buffer_and_offers_the_first_word() {
        let engine = ToyEngine::new();
        let conversion = engine.convert("kraikinkai", &LeftContext::default());
        assert_eq!(conversion.full[0].text, "ใครกินไก่");
        assert_eq!(conversion.full[0].latin_len, 10);
        assert_eq!(conversion.prefix[0].text, "ใคร");
        assert_eq!(conversion.prefix[0].latin_len, 4);
        assert_eq!(conversion.prefix[1].text, "ไกล");
    }

    #[test]
    fn one_word_buffer_lists_its_homophones_as_full_readings() {
        let engine = ToyEngine::new();
        let conversion = engine.convert("kon", &LeftContext::default());
        let texts: Vec<&str> = conversion.full.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["คน", "ก้น", "ค้น"]);
        assert!(conversion.prefix.is_empty());
    }

    #[test]
    fn a_tone_digit_goes_with_the_word_before_it() {
        let engine = ToyEngine::new();
        let conversion = engine.convert("mai2dee0", &LeftContext::default());
        assert_eq!(conversion.full[0].text, "ไม่ดี");
        assert_eq!(conversion.full[0].latin_len, 8);
        assert_eq!(conversion.full[0].words[0].latin, 0..4);
        assert_eq!(conversion.full[0].words[1].latin, 4..8);
        assert_eq!(conversion.prefix[0].latin_len, 4);
        // A digit that is no tone is not read.
        assert!(
            engine
                .convert("mai7", &LeftContext::default())
                .full
                .is_empty()
        );
    }

    #[test]
    fn unknown_letters_give_no_full_reading() {
        let engine = ToyEngine::new();
        let conversion = engine.convert("konzzz", &LeftContext::default());
        assert!(conversion.full.is_empty());
        assert_eq!(conversion.prefix[0].text, "คน");
    }
}
