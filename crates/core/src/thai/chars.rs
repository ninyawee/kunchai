//! Thai letters: what each consonant sounds like at the start and at the end of a syllable,
//! and which signs are vowels, tone marks and cancellers.

use crate::phon::{Coda, Glide, Onset};

/// ◌์, which silences the letter under it.
pub(super) const THANTHAKHAT: char = '\u{0E4C}';
/// ◌ฺ, which a respelling puts under the first letter of a cluster or a silent leading ห.
pub(super) const PHINTHU: char = '\u{0E3A}';
/// ◌ํ, which with a following า is the vowel ◌ำ typed as two characters.
pub(super) const NIKHAHIT: char = '\u{0E4D}';
/// ◌็, which shortens a vowel.
pub(super) const MAI_TAIKHU: char = '\u{0E47}';
/// ◌่, the first tone mark.
pub(super) const MAI_EK: char = '\u{0E48}';
/// ◌้, ◌๊ and ◌๋, the second, third and fourth tone marks.
pub(super) const MAI_THO: char = '\u{0E49}';
pub(super) const MAI_TRI: char = '\u{0E4A}';
pub(super) const MAI_CHATTAWA: char = '\u{0E4B}';

/// The three consonant classes of Thai spelling. Leading consonants of different classes take
/// an unwritten vowel with different likelihoods.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Class {
    High,
    Mid,
    Low,
}

/// True for the 44 consonant letters ก to ฮ (ฤ and ฦ are vowels here).
pub(super) fn is_consonant(c: char) -> bool {
    matches!(c, 'ก'..='ฮ') && c != 'ฤ' && c != 'ฦ'
}

/// The sound a consonant letter makes at the start of a syllable. อ is the empty onset.
pub(super) fn onset(c: char) -> Option<Onset> {
    Some(match c {
        'ก' => Onset::K,
        'ข' | 'ฃ' | 'ค' | 'ฅ' | 'ฆ' => Onset::Kh,
        'ง' => Onset::Ng,
        'จ' => Onset::C,
        'ฉ' | 'ช' | 'ฌ' => Onset::Ch,
        'ซ' | 'ศ' | 'ษ' | 'ส' => Onset::S,
        'ญ' | 'ย' => Onset::Y,
        'ฎ' | 'ด' => Onset::D,
        'ฏ' | 'ต' => Onset::T,
        'ฐ' | 'ฑ' | 'ฒ' | 'ถ' | 'ท' | 'ธ' => Onset::Th,
        'ณ' | 'น' => Onset::N,
        'บ' => Onset::B,
        'ป' => Onset::P,
        'ผ' | 'พ' | 'ภ' => Onset::Ph,
        'ฝ' | 'ฟ' => Onset::F,
        'ม' => Onset::M,
        'ร' => Onset::R,
        'ล' | 'ฬ' => Onset::L,
        'ว' => Onset::W,
        'ห' | 'ฮ' => Onset::H,
        'อ' => Onset::None,
        _ => return None,
    })
}

/// The sound a consonant letter makes at the end of a syllable in ordinary spelling.
/// ฉ ฌ ผ ฝ ห อ ฮ never end one.
pub(super) fn coda(c: char) -> Option<Coda> {
    Some(match c {
        'ก' | 'ข' | 'ค' | 'ฆ' => Coda::K,
        'ง' => Coda::Ng,
        'จ' | 'ช' | 'ซ' | 'ฎ' | 'ฏ' | 'ฐ' | 'ฑ' | 'ฒ' | 'ด' | 'ต' | 'ถ' | 'ท' | 'ธ' | 'ศ' | 'ษ'
        | 'ส' => Coda::T,
        'บ' | 'ป' | 'พ' | 'ฟ' | 'ภ' => Coda::P,
        'น' | 'ณ' | 'ญ' | 'ร' | 'ล' | 'ฬ' => Coda::N,
        'ม' => Coda::M,
        'ย' => Coda::Y,
        'ว' => Coda::W,
        _ => return None,
    })
}

/// The sound of a cluster's second letter.
pub(super) fn glide(c: char) -> Option<Glide> {
    match c {
        'ร' => Some(Glide::R),
        'ล' => Some(Glide::L),
        'ว' => Some(Glide::W),
        _ => None,
    }
}

/// The class of a consonant letter.
pub(super) fn class(c: char) -> Class {
    match c {
        'ข' | 'ฃ' | 'ฉ' | 'ฐ' | 'ถ' | 'ผ' | 'ฝ' | 'ศ' | 'ษ' | 'ส' | 'ห' => {
            Class::High
        }
        'ก' | 'จ' | 'ฎ' | 'ฏ' | 'ด' | 'ต' | 'บ' | 'ป' | 'อ' => Class::Mid,
        _ => Class::Low,
    }
}

/// True for the letters a leading ห silences itself before: หง หญ หน หม หย หร หล หว.
pub(super) fn takes_leading_ho(c: char) -> bool {
    matches!(c, 'ง' | 'ญ' | 'น' | 'ม' | 'ย' | 'ร' | 'ล' | 'ว')
}

/// True for the nasals and approximants, which never take an unwritten vowel as a leading
/// consonant inside a vowel frame.
pub(super) fn is_sonorant(c: char) -> bool {
    takes_leading_ho(c) || matches!(c, 'ณ' | 'ฬ')
}

/// True for the vowels written before the consonant they follow in speech: เ แ โ ใ ไ.
pub(super) fn is_pre_vowel(c: char) -> bool {
    matches!(c, 'เ' | 'แ' | 'โ' | 'ใ' | 'ไ')
}

/// True for the vowel signs written above or below a consonant: ◌ั ◌ิ ◌ี ◌ึ ◌ื ◌ุ ◌ู ◌็.
pub(super) fn is_vowel_mark(c: char) -> bool {
    matches!(c, 'ั' | 'ิ' | 'ี' | 'ึ' | 'ื' | 'ุ' | 'ู' | MAI_TAIKHU)
}

/// True for the vowels written after a consonant on the line: ะ า ำ.
pub(super) fn is_post_vowel(c: char) -> bool {
    matches!(c, 'ะ' | 'า' | 'ำ')
}

/// True for the four tone marks ◌่ ◌้ ◌๊ ◌๋.
pub(super) fn is_tone_mark(c: char) -> bool {
    matches!(c, '\u{0E48}'..='\u{0E4B}')
}

/// True for anything that, written right after a consonant, makes that consonant the start of
/// a syllable of its own or silences it, so it cannot be the plain final of the one before.
pub(super) fn attaches_to_consonant(c: char) -> bool {
    is_vowel_mark(c) || is_post_vowel(c) || c == THANTHAKHAT
}
