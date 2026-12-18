//! Thai script to sounds. See docs/spec.md, "Thai spelling to sound".
//!
//! Three readers, all pure:
//! - `parse_ipa` reads the IPA Wiktionary gives for a Thai word.
//! - `read_respelling` reads Wiktionary's hyphenated phonemic respelling (อะ-นา-คด).
//! - `g2p` reads ordinary spelling by rule and returns the k most likely readings.
//!
//! Each has a `_toned` twin that gives the same syllables with the tone of each: from the
//! tone letters for IPA, and by the rules of the script (`tone`) for the other two.

use crate::prelude::*;
mod chars;
mod frames;
mod g2p;
mod ipa;
mod respelling;
mod tone;

use crate::phon::{Reading, Syl, Tone};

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

/// Reads IPA as `parse_ipa` does, giving the same syllables, each with its tone:
/// `/ʔa˨˩.naː˧.kʰot̚˦˥/` gives low, mid, high. A syllable written with no tone letters, or
/// with letters that are no Thai tone, has `None`. Where alternatives joined by `~` differ
/// in tone, the first one's tones are given.
pub fn parse_ipa_toned(ipa: &str) -> Option<Vec<(Syl, Option<Tone>)>> {
    ipa::parse_toned(ipa)
}

/// Reads a hyphen-separated Thai phonemic respelling, one written syllable per part.
/// `None` if any part cannot be read.
pub fn read_respelling(respelling: &str) -> Option<Vec<Syl>> {
    respelling::read(respelling)
}

/// Reads a respelling as `read_respelling` does, giving the same syllables, each with the tone
/// its spelling gives by rule: the class of the consonant that sets it (a silent ห written
/// with phinthu, หฺนม, makes a sonorant high), the tone mark, and whether the syllable is
/// live or dead. A macron forces mid. Words said with another tone than they are written
/// with (ไหม as a question particle, said high) are not known here.
pub fn read_respelling_toned(respelling: &str) -> Option<Vec<(Syl, Tone)>> {
    respelling::read_toned(respelling)
}

/// Reads a Thai word by spelling rules. Returns at most `k` readings and never more than 16,
/// most likely first, with `penalty` 0.0 for the first and the cost difference to it for the
/// rest. Empty if the word has no reading: not Thai script, a spelling the rules do not
/// cover, or more than 96 characters.
pub fn g2p(word: &str, k: usize) -> Vec<Reading> {
    g2p::read(word, k)
}

/// Reads a word as `g2p` does, giving the same readings in the same order, each with one tone
/// per syllable by the rules of the script. Beyond what `read_respelling_toned` does with a
/// respelling, ordinary spelling leaves two things to guess. A silent อ sets the tone of ย in
/// อยู่ อย่า อย่าง อยาก. A high or mid consonant read with an unwritten a before a sonorant
/// (ขนม kha-nom, ตลาด ta-lat) usually sets the tone of the next syllable too, as if a silent ห
/// were written; Indic words often do not (สมาคม sa-ma-khom), and the rule takes the usual
/// case. ก็ is said falling.
pub fn g2p_toned(word: &str, k: usize) -> Vec<(Reading, Vec<Tone>)> {
    g2p::read_toned(word, k)
}
