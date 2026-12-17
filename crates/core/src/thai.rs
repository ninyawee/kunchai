//! Thai script to sounds. See docs/spec.md, "Thai spelling to sound".
//!
//! Three readers, all pure:
//! - `parse_ipa` reads the IPA Wiktionary gives for a Thai word.
//! - `read_respelling` reads Wiktionary's hyphenated phonemic respelling (อะ-นา-คด).
//! - `g2p` reads ordinary spelling by rule and returns the k most likely readings.

use crate::prelude::*;
mod chars;
mod frames;
mod g2p;
mod ipa;
mod respelling;

use crate::phon::{Reading, Syl};

/// True for a character a lexicon word may be written with: the Thai consonants, vowels,
/// tone marks and signs (U+0E01–U+0E3A and U+0E40–U+0E4E), without ฯ and ๆ. Thai digits and
/// the baht sign are outside it. This is the one definition; the lexicon build and the
/// evaluation set's reader both use it.
pub fn is_word_char(c: char) -> bool {
    matches!(c, '\u{0E01}'..='\u{0E3A}' | '\u{0E40}'..='\u{0E4E}') && c != 'ฯ' && c != 'ๆ'
}

/// Reads one Wiktionary-style IPA transcription of a Thai word, tones ignored:
/// `/ʔa˨˩.naː˧.kʰot̚˦˥/` gives three syllables. `None` if any syllable cannot be read.
pub fn parse_ipa(ipa: &str) -> Option<Vec<Syl>> {
    ipa::parse(ipa)
}

/// Reads a hyphen-separated Thai phonemic respelling, one written syllable per part.
/// `None` if any part cannot be read.
pub fn read_respelling(respelling: &str) -> Option<Vec<Syl>> {
    respelling::read(respelling)
}

/// Reads a Thai word by spelling rules. Returns at most `k` readings and never more than 16,
/// most likely first, with `penalty` 0.0 for the first and the cost difference to it for the
/// rest. Empty if the word has no reading: not Thai script, a spelling the rules do not
/// cover, or more than 96 characters.
pub fn g2p(word: &str, k: usize) -> Vec<Reading> {
    g2p::read(word, k)
}
