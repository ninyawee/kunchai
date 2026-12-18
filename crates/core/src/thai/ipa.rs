//! Reader for the IPA Wiktionary prints for Thai words.
//!
//! Two notations are read. The broad one comes from Wiktionary's pronunciation module:
//! `/ʔa˨˩.naː˧.kʰot̚˦˥/`. The narrow one is typed by hand in some Thai-edition entries:
//! `[kʰä˩.nõm˩˥.pʰäk̚˩.käːt̚˩]`, with a centralised a, nasalised vowels and spelt-out
//! diphthongs. Both put a dot between syllables and Chao tone letters after each one.
//! Transcriptions that mark tone with accents, or that leave syllables unseparated, are
//! refused.

use crate::phon::{Coda, Glide, Onset, Syl, Tone, Vowel};
use crate::prelude::*;

const COMBINING_DIAERESIS: char = '\u{0308}';
const COMBINING_TILDE: char = '\u{0303}';
const UNRELEASED: char = '\u{031A}';
const LENGTH: char = 'ː';

/// Reads a whole transcription, delimiters included. Alternatives joined by `~` are read only
/// when they are the same once tone is dropped.
pub(super) fn parse(ipa: &str) -> Option<Vec<Syl>> {
    parse_toned(ipa).map(|toned| toned.into_iter().map(|(syl, _)| syl).collect())
}

/// Reads a whole transcription as `parse` does, with the tone of each syllable: `None` for a
/// syllable written with no tone letters or with letters that are no Thai tone. When
/// alternatives joined by `~` differ only in tone (`[kʰä˥.näj˧ ~ kʰä˧.näj˧]`), the first
/// alternative's tones are given: Wiktionary lists the usual one first.
pub(super) fn parse_toned(ipa: &str) -> Option<Vec<(Syl, Option<Tone>)>> {
    let text = ipa.trim();
    let body = text
        .strip_prefix('/')
        .and_then(|rest| rest.strip_suffix('/'))
        .or_else(|| {
            text.strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
        })?;
    let mut agreed: Option<Vec<(Syl, Option<Tone>)>> = None;
    for alternative in body.split('~') {
        let syls = transcription(alternative.trim())?;
        match &agreed {
            Some(first)
                if first.len() != syls.len()
                    || first.iter().zip(&syls).any(|(a, b)| a.0 != b.0) =>
            {
                return None;
            }
            Some(_) => {}
            None => agreed = Some(syls),
        }
    }
    agreed
}

/// Reads dot-separated syllables. A bound form ends in a dot (a prefix) or starts with one (a
/// suffix); that dot is dropped.
fn transcription(body: &str) -> Option<Vec<(Syl, Option<Tone>)>> {
    let body = body.strip_suffix('.').unwrap_or(body);
    let body = body.strip_prefix('.').unwrap_or(body);
    body.split('.').map(syllable).collect()
}

/// A cursor over the characters of one syllable.
struct Cursor<'a> {
    rest: &'a str,
}

impl Cursor<'_> {
    /// Consumes `text` if the rest starts with it.
    fn eat(&mut self, text: &str) -> bool {
        match self.rest.strip_prefix(text) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    /// Consumes one character if it is `c`.
    fn eat_char(&mut self, c: char) -> bool {
        match self.rest.strip_prefix(c) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    /// Consumes the first of `table` the rest starts with, and gives its value. Longer
    /// spellings come first in each table.
    fn eat_any<T: Copy>(&mut self, table: &[(&str, T)]) -> Option<T> {
        table
            .iter()
            .find(|(text, _)| self.rest.starts_with(text))
            .map(|&(text, value)| {
                self.rest = &self.rest[text.len()..];
                value
            })
    }
}

const ONSETS: &[(&str, Onset)] = &[
    ("t\u{0361}ɕʰ", Onset::Ch),
    ("t\u{0361}ɕ", Onset::C),
    ("kʰ", Onset::Kh),
    ("tʰ", Onset::Th),
    ("pʰ", Onset::Ph),
    ("ʔ", Onset::None),
    ("k", Onset::K),
    ("ŋ", Onset::Ng),
    ("s", Onset::S),
    ("j", Onset::Y),
    ("d", Onset::D),
    ("t", Onset::T),
    ("n", Onset::N),
    ("b", Onset::B),
    ("p", Onset::P),
    ("f", Onset::F),
    ("m", Onset::M),
    ("r", Onset::R),
    ("l", Onset::L),
    ("w", Onset::W),
    ("h", Onset::H),
];

const GLIDES: &[(&str, Glide)] = &[("r", Glide::R), ("l", Glide::L), ("w", Glide::W)];

/// Vowel letters, with the hand-typed forms: ä for a, and the precomposed nasal vowels
/// ĩ ũ ẽ õ.
const VOWELS: &[(&str, Vowel)] = &[
    ("a", Vowel::A),
    ("\u{00E4}", Vowel::A),
    ("i", Vowel::I),
    ("\u{0129}", Vowel::I),
    ("ɯ", Vowel::Ue),
    ("u", Vowel::U),
    ("\u{0169}", Vowel::U),
    ("e", Vowel::E),
    ("\u{1EBD}", Vowel::E),
    ("ɛ", Vowel::Ae),
    ("o", Vowel::O),
    ("\u{00F5}", Vowel::O),
    ("ɔ", Vowel::Oo),
    ("ɤ", Vowel::Oe),
];

/// The finals. `t͡ɕʰ`, `s`, `l` and `f` are loan finals, folded as `phon` says.
const CODAS: &[(&str, Coda)] = &[
    ("t\u{0361}ɕʰ", Coda::T),
    ("k", Coda::K),
    ("t", Coda::T),
    ("p", Coda::P),
    ("n", Coda::N),
    ("m", Coda::M),
    ("ŋ", Coda::Ng),
    ("j", Coda::Y),
    ("w", Coda::W),
    ("s", Coda::T),
    ("l", Coda::N),
    ("f", Coda::P),
];

/// Reads one syllable: onset, optional glide, vowel, optional final, tone letters.
fn syllable(text: &str) -> Option<(Syl, Option<Tone>)> {
    let mut at = Cursor { rest: text };
    let onset = at.eat_any(ONSETS)?;
    let glide = at.eat_any(GLIDES).unwrap_or(Glide::None);
    let (onset, glide) = plain_onset(onset, glide);

    let first = at.eat_any(VOWELS)?;
    at.eat_char(COMBINING_DIAERESIS);
    at.eat_char(COMBINING_TILDE);
    let long = at.eat_char(LENGTH) || at.eat("(ː)");
    let (vowel, long) = match (first, offglide(&mut at)) {
        (vowel, false) => (vowel, long),
        (Vowel::I, true) => (Vowel::Ia, true),
        (Vowel::Ue, true) => (Vowel::Uea, true),
        (Vowel::U, true) => (Vowel::Ua, true),
        (_, true) => return None,
    };
    if vowel.is_diphthong() {
        // The narrow notation sometimes puts the length mark after the whole diphthong.
        at.eat_char(LENGTH);
    }

    let coda = match at.eat_any(CODAS) {
        Some(coda) => {
            at.eat_char(UNRELEASED);
            // A loan word may end in two consonants (เซ็กส์ `sek̚s`); Thai keeps the first.
            let _ = at.eat("s") || at.eat("f");
            coda
        }
        None => {
            // A glottal stop closes a short open syllable; it is not a final consonant.
            let _ = at.eat("ʔ") || at.eat("(ʔ)");
            Coda::None
        }
    };

    let letters = at.rest;
    letters
        .trim_start_matches(['˥', '˦', '˧', '˨', '˩'])
        .is_empty()
        .then(|| {
            (
                Syl::new(onset, glide, vowel, long, coda),
                Tone::from_letters(letters),
            )
        })
}

/// Consumes the second half of a diphthong: `a̯` in the broad notation, `ä` in the narrow.
fn offglide(at: &mut Cursor) -> bool {
    if at.eat("a\u{032F}") {
        return true;
    }
    if at.eat("\u{00E4}") || at.eat("a\u{0308}") {
        at.eat_char(COMBINING_TILDE);
        return true;
    }
    false
}

/// Three onsets in the data are artefacts of the respelling they were generated from, not
/// clusters anyone says: `hw` (a silent leading ห read aloud), `sr` and `ml`.
pub(super) fn plain_onset(onset: Onset, glide: Glide) -> (Onset, Glide) {
    match (onset, glide) {
        (Onset::H, Glide::W) => (Onset::W, Glide::None),
        (Onset::S, Glide::R) => (Onset::S, Glide::None),
        (Onset::M, Glide::L) => (Onset::M, Glide::None),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phon::show;

    fn read(ipa: &str) -> String {
        parse(ipa).map(|syls| show(&syls)).unwrap_or_default()
    }

    fn tones(ipa: &str) -> Vec<Option<Tone>> {
        parse_toned(ipa)
            .map(|toned| toned.into_iter().map(|(_, tone)| tone).collect())
            .unwrap_or_default()
    }

    #[test]
    fn tones_are_read_beside_the_syllables() {
        use Tone::*;
        assert_eq!(
            tones("/ʔa˨˩.naː˧.kʰot̚˦˥/"),
            [Some(Low), Some(Mid), Some(High)]
        );
        assert_eq!(tones("/mia̯w˩˩˦/"), [Some(Rising)]);
        assert_eq!(tones("/t͡ɕʰɔːp̚˥˩/"), [Some(Falling)]);
        assert_eq!(
            tones("[kʰä˩.nõm˩˥.pʰäk̚˩.käːt̚˩]"),
            [Some(Low), Some(Rising), Some(Low), Some(Low)]
        );
        assert_eq!(tones("[kʰä˥.näj˧ ~ kʰä˧.näj˧]"), [Some(High), Some(Mid)]);
        // No tone letters, or letters that are no Thai tone: the syllable is read, toneless.
        assert_eq!(tones("/kʰon/"), [None]);
        assert_eq!(tones("/kʰon˧˧.kʰon˧/"), [None, Some(Mid)]);
        assert_eq!(tones("/kʰon˧..kʰon˧/"), []);
    }

    #[test]
    fn broad_notation() {
        assert_eq!(read("/ʔa˨˩.naː˧.kʰot̚˦˥/"), "ʔa.naː.kʰot");
        assert_eq!(read("/kʰraj˧/"), "kʰraj");
        assert_eq!(read("/t͡ɕɤː˧/"), "t͡ɕɤː");
        assert_eq!(read("/t͡ɕʰɔːp̚˥˩/"), "t͡ɕʰɔːp");
        assert_eq!(read("/mia̯w˩˩˦/"), "miaw");
        assert_eq!(read("/rɯa̯˧/"), "rɯa");
        assert_eq!(read("/sua̯j˩˩˦/"), "suaj");
        assert_eq!(read("/ŋaːn˧/"), "ŋaːn");
    }

    #[test]
    fn glottal_stop_is_an_onset_but_never_a_final() {
        assert_eq!(read("/kaʔ˨˩/"), "ka");
        assert_eq!(read("/kaːn˧.ʔeʔ˨˩.ʔaʔ˨˩/"), "kaːn.ʔe.ʔa");
        assert_eq!(read("/du˨˩.ʔaːʔ˧/"), "du.ʔaː");
        assert_eq!(read("/pʰua̯ʔ˨˩/"), "pʰua");
    }

    #[test]
    fn bound_forms_end_in_a_dot() {
        assert_eq!(read("/ʔa˨˩.naː˧.kʰot̚˦˥.ta˨˩./"), "ʔa.naː.kʰot.ta");
    }

    #[test]
    fn loan_finals_fold() {
        assert_eq!(read("/kʰeːs˦˥/"), "kʰeːt");
        assert_eq!(read("/kit͡ɕʰ˨˩/"), "kit");
        assert_eq!(read("/kɔː˧.ril˧.laː˥˩/"), "kɔː.rin.laː");
        assert_eq!(read("/kraːf˦˥/"), "kraːp");
        assert_eq!(read("/sek̚s˦˥/"), "sek");
        assert_eq!(read("/ʔajs˧.kʰriːm˧/"), "ʔaj.kʰriːm");
    }

    #[test]
    fn artefact_onsets_become_plain() {
        assert_eq!(read("/kaːn˧.hwan˨˩.waj˩˩˦/"), "kaːn.wan.waj");
        assert_eq!(read("/sri˨˩.kʰaːn˧/"), "si.kʰaːn");
        assert_eq!(read("/mlaːk̚˥˩/"), "maːk");
        // A real cluster stays.
        assert_eq!(read("/t͡ɕan˧.t͡ɕwaː˥˩/"), "t͡ɕan.t͡ɕwaː");
    }

    #[test]
    fn narrow_notation() {
        assert_eq!(read("[kʰä˩.nõm˩˥.pʰäk̚˩.käːt̚˩]"), "kʰa.nom.pʰak.kaːt");
        assert_eq!(read("[kʰɔ̃ːŋ˩˥.kʰlä̃ŋ˩˥]"), "kʰɔːŋ.kʰlaŋ");
        assert_eq!(read("[tu(ː)ä˧.kä̃ːn˧]"), "tua.kaːn");
        assert_eq!(read("[bäː˧.ri(ː)ä̃n˧]"), "baː.rian");
        assert_eq!(read("[kʰä˩.nɔ̃ŋ˩˥.nɯːä˦˥]"), "kʰa.nɔŋ.nɯa");
        assert_eq!(read("[pʰi(ʔ)˩.wäː˥˩]"), "pʰi.waː");
    }

    #[test]
    fn alternatives_must_agree_without_tone() {
        assert_eq!(read("[kʰä˥.näj˧ ~ kʰä˧.näj˧]"), "kʰa.naj");
        assert_eq!(read("[kʰä˥.näj˧ ~ kʰäː˧.näj˧]"), "");
    }

    #[test]
    fn what_cannot_be_read_cleanly_is_refused() {
        // Tone as accents, syllables run together or split by spaces.
        assert_eq!(read("[kʰádiː ànatʰǎː]"), "");
        assert_eq!(read("[kʰót̚ krít̚]"), "");
        assert_eq!(read("/dì.rèːk/"), "");
        // Not one transcription.
        assert_eq!(read("/laːn˩˩˦+taː˧/"), "");
        assert_eq!(read("/-rɯː-/"), "");
        // An unsegmented respelling upstream gave a final no Thai syllable has.
        assert_eq!(read("/kʰonm˩˩˦.dɔːk̚˨˩.t͡ɕɔːk̚˨˩/"), "");
        // No delimiters, nothing inside them, an empty syllable.
        assert_eq!(read("kʰon˧"), "");
        assert_eq!(read("//"), "");
        assert_eq!(read("/kʰon˧..kʰon˧/"), "");
        assert_eq!(read(""), "");
    }
}
