//! Thai script to sounds. See docs/spec.md, "Thai spelling to sound".
//!
//! Three readers, all pure:
//! - `parse_ipa` reads the IPA Wiktionary gives for a Thai word.
//! - `read_respelling` reads Wiktionary's hyphenated phonemic respelling (อะ-นา-คด).
//! - `g2p` reads ordinary spelling by rule and returns the k most likely readings.

use crate::phon::{Reading, Syl};

/// Reads one Wiktionary-style IPA transcription of a Thai word, tones ignored:
/// `/ʔa˨˩.naː˧.kʰot̚˦˥/` gives three syllables. `None` if any syllable cannot be read.
pub fn parse_ipa(_ipa: &str) -> Option<Vec<Syl>> {
    None
}

/// Reads a hyphen-separated Thai phonemic respelling, one written syllable per part.
/// `None` if any part cannot be read.
pub fn read_respelling(_respelling: &str) -> Option<Vec<Syl>> {
    None
}

/// Reads a Thai word by spelling rules. Returns at most `k` readings, most likely first, with
/// `penalty` 0.0 for the first and the cost difference to it for the rest. Empty if the word
/// has no reading (not Thai script, or a spelling the rules do not cover).
pub fn g2p(_word: &str, _k: usize) -> Vec<Reading> {
    Vec::new()
}
