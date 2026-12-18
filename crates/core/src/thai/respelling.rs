//! Reader for the phonemic respelling Wiktionary writes for a Thai word: `อะ-นา-คด`.
//!
//! A respelling is Thai script that is read exactly as written, one syllable per part. It
//! says what ordinary spelling leaves out, in its own notation:
//! - phinthu under the first letter of a cluster (`กฺระ`), and under a leading ห that only
//!   sets the tone (`ไหฺม`, `หฺมา`). Without phinthu a second consonant is a vowel or a final.
//! - mai taikhu on any vowel, even next to a tone mark, to say the vowel is short
//!   (`แม็้ว`, `เล็่ม`, `เงิ็น`).
//! - a macron in the tone mark's place for a forced mid tone.
//! - `ฯ` for a final glottal stop in Arabic loans.

use super::chars::{self, MAI_TAIKHU, PHINTHU};
use super::frames::{Finals, Rime, rimes};
use super::ipa::plain_onset;
use super::tone;
use crate::phon::{Coda, Glide, Onset, Syl, Tone, Vowel};
use crate::prelude::*;

/// The macron that stands where a tone mark would, forcing a mid tone.
const MACRON: char = '\u{0304}';
/// Final glottal stop in a respelling.
const PAIYANNOI: char = 'ฯ';

/// Reads a whole respelling: syllables joined by hyphens or en dashes, words by spaces. A
/// bound form ends in a hyphen.
pub(super) fn read(respelling: &str) -> Option<Vec<Syl>> {
    read_toned(respelling).map(|toned| toned.into_iter().map(|(syl, _)| syl).collect())
}

/// Reads a whole respelling as `read` does, with the tone of each syllable by rule.
pub(super) fn read_toned(respelling: &str) -> Option<Vec<(Syl, Tone)>> {
    let mut syls = Vec::new();
    let mut frames = Vec::new();
    for part in respelling.split([' ', '-', '–']) {
        if !part.is_empty() {
            let syl = syllable(part, &mut frames)?;
            syls.push((syl, tone_of(part, syl)));
        }
    }
    (!syls.is_empty()).then_some(syls)
}

/// The tone of a respelt syllable that reads as `syl`. A respelling writes the consonant
/// that sets the tone first (after a vowel written before it), or a silent ห with phinthu
/// before it (หฺนม); the tone mark is the one written, and a macron forces mid.
///
/// A part that is just ก็ copies the word as written rather than respelling it, and the word
/// is said falling, as `g2p` reads it: Wiktionary respells ก็ itself เก้าะ or ก้อ. The rule
/// for a mid consonant in a dead syllable would give low.
fn tone_of(part: &str, syl: Syl) -> Tone {
    if part.contains(MACRON) {
        return Tone::Mid;
    }
    if part == "ก็" {
        return Tone::Falling;
    }
    let mark = part.chars().rfind(|&c| chars::is_tone_mark(c));
    let letters: Vec<char> = part
        .chars()
        .filter(|&c| !chars::is_tone_mark(c) && c != MAI_TAIKHU)
        .collect();
    let j = usize::from(letters.first().is_some_and(|&c| chars::is_pre_vowel(c)));
    let class = match letters.get(j..) {
        Some(['ห', PHINTHU, ..]) => chars::Class::High,
        Some([first, ..]) => chars::class(*first),
        _ => chars::Class::Mid,
    };
    let life = tone::life(syl, letters.contains(&'ะ'), letters.contains(&PAIYANNOI));
    tone::by_rule(class, mark, life)
}

/// Reads one respelt syllable. `frames` is scratch space.
fn syllable(part: &str, frames: &mut Vec<Rime>) -> Option<Syl> {
    let mut short = false;
    let mut s = Vec::with_capacity(8);
    for c in part.chars() {
        if c == MAI_TAIKHU {
            short = true;
        } else if !chars::is_tone_mark(c) && c != MACRON {
            s.push(c);
        }
    }
    // ก็ on its own: the one syllable whose only vowel sign is mai taikhu.
    if short && s.len() == 1 {
        let onset = chars::onset(s[0])?;
        return Some(Syl::new(onset, Glide::None, Vowel::Oo, false, Coda::None));
    }
    let pre = s.first().copied().filter(|&c| chars::is_pre_vowel(c));
    let j = usize::from(pre.is_some());
    let first = *s.get(j)?;

    let syl = if first == 'ห' && s.get(j + 1) == Some(&PHINTHU) {
        // Silent leading ห; the next letter is the onset and may itself head a cluster.
        let onset = chars::onset(*s.get(j + 2)?)?;
        match marked_glide(&s, j + 3) {
            Some(glide) => rime(&s, j + 5, pre, onset, glide, frames),
            None => rime(&s, j + 3, pre, onset, Glide::None, frames),
        }
    } else {
        let onset = chars::onset(first)?;
        match marked_glide(&s, j + 1) {
            Some(glide) => rime(&s, j + 3, pre, onset, glide, frames),
            None => rime(&s, j + 1, pre, onset, Glide::None, frames).or_else(|| {
                // A cluster written without its phinthu: read the second letter as a glide
                // only when it cannot be a vowel or a final.
                let glide = chars::glide(*s.get(j + 1)?)?;
                rime(&s, j + 2, pre, onset, glide, frames)
            }),
        }
    }?;
    Some(if short { syl.with_long(false) } else { syl })
}

/// The glide of a cluster marked with phinthu at `s[at]`: `ฺร`, `ฺล` or `ฺว`.
fn marked_glide(s: &[char], at: usize) -> Option<Glide> {
    if s.get(at) == Some(&PHINTHU) {
        chars::glide(*s.get(at + 1)?)
    } else {
        None
    }
}

/// Reads the vowel and final at `s[j..]`, which must use up the syllable.
fn rime(
    s: &[char],
    j: usize,
    pre: Option<char>,
    onset: Onset,
    glide: Glide,
    frames: &mut Vec<Rime>,
) -> Option<Syl> {
    let (onset, glide) = plain_onset(onset, glide);
    rimes(s, j, pre, frames);
    frames.iter().find_map(|frame| {
        let (vowel, long, coda) = finish(frame, pre, &s[frame.end..])?;
        Some(Syl::new(onset, glide, vowel, long, coda))
    })
}

/// Fits a written vowel to the letters after it. A second final letter can only be the s or
/// f that ends a loan cluster (เซ็กส, มันส, ไล้ฟ), and is not said.
fn finish(frame: &Rime, pre: Option<char>, rest: &[char]) -> Option<(Vowel, bool, Coda)> {
    let finals = match rest {
        [] => None,
        [one] | [one, 'ส' | 'ซ' | 'ฟ'] => Some(final_sound(*one)?),
        _ => return None,
    };
    let (vowel, long) = (frame.vowel, frame.long);
    match (frame.finals, finals) {
        (Finals::Never, None) => Some((vowel, long, frame.coda)),
        // เม้าส, ไอ๊ส: a loan consonant after a vowel that already ends in a glide.
        (Finals::Never, Some(_)) if rest.len() == 1 && frame.coda != Coda::None => {
            Some((vowel, long, frame.coda))
        }
        (Finals::Never, Some(_)) => None,
        (Finals::Optional, None) => Some((vowel, long, Coda::None)),
        // An open เ◌ิ is the short vowel of เ◌อะ.
        (Finals::Required, None) if pre == Some('เ') && vowel == Vowel::Oe => {
            Some((vowel, false, Coda::None))
        }
        (Finals::Required, None) => None,
        (Finals::RoHan, None) => Some((vowel, long, Coda::N)),
        // A consonant alone is read with a; with ร alone it is ɔːn, as in กร.
        (Finals::Unwritten, None) => Some((Vowel::A, false, Coda::None)),
        (Finals::Unwritten, Some(_)) if rest == ['ร'] => Some((Vowel::Oo, true, Coda::N)),
        (_, Some(coda)) => Some((vowel, long, coda)),
    }
}

/// The sound of a final letter in a respelling. Unlike ordinary spelling, any stop letter may
/// stand there, and `ฯ` is a glottal stop, which is no final at all.
fn final_sound(c: char) -> Option<Coda> {
    match c {
        PAIYANNOI => Some(Coda::None),
        'ฃ' | 'ฅ' => Some(Coda::K),
        'ฉ' | 'ฌ' => Some(Coda::T),
        'ผ' | 'ฝ' => Some(Coda::P),
        _ => chars::coda(c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phon::show;

    fn say(respelling: &str) -> String {
        read(respelling).map(|syls| show(&syls)).unwrap_or_default()
    }

    fn tones(respelling: &str) -> String {
        read_toned(respelling)
            .map(|toned| {
                toned
                    .iter()
                    .map(|(_, tone)| tone.name())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default()
    }

    #[test]
    fn tones_by_rule() {
        assert_eq!(tones("อะ-นา-คด"), "low mid high");
        assert_eq!(tones("ขะ-หฺนม"), "low rising");
        assert_eq!(tones("ตะ-หฺลาด"), "low low");
        assert_eq!(tones("หฺย่า"), "low");
        assert_eq!(tones("ไหฺม"), "rising");
        assert_eq!(tones("ไม้"), "high");
        assert_eq!(tones("ค่ะ"), "falling");
        assert_eq!(tones("เก้าะ"), "falling");
        assert_eq!(tones("มาก"), "falling");
        assert_eq!(tones("นก"), "high");
        assert_eq!(tones("เรียก"), "falling");
        assert_eq!(tones("ผัวะ"), "low");
        assert_eq!(tones("เป๊ะ"), "high");
        assert_eq!(tones("แม็้ว"), "high");
        assert_eq!(tones("ค̄อฯ"), "mid");
        assert_eq!(tones("กอ ไก่"), "mid low");
        assert_eq!(tones("หา"), "rising");
        assert_eq!(tones("ก็-ตาม"), "falling mid");
    }

    #[test]
    fn plain_syllables() {
        assert_eq!(say("อะ-นา-คด"), "ʔa.naː.kʰot");
        assert_eq!(say("คน"), "kʰon");
        assert_eq!(say("กิน"), "kin");
        assert_eq!(say("ไข่"), "kʰaj");
        assert_eq!(say("เจอ"), "t͡ɕɤː");
        assert_eq!(say("ชอบ"), "t͡ɕʰɔːp");
        assert_eq!(say("เลย"), "lɤːj");
        assert_eq!(say("เรา"), "raw");
        assert_eq!(say("น้ำ"), "nam");
        assert_eq!(say("มือ"), "mɯː");
        assert_eq!(say("ยี่-ปุ่น"), "jiː.pun");
    }

    #[test]
    fn diphthongs_and_their_finals() {
        assert_eq!(say("เสีย"), "sia");
        assert_eq!(say("เรียน"), "rian");
        assert_eq!(say("เรือ"), "rɯa");
        assert_eq!(say("เพื่อน"), "pʰɯan");
        assert_eq!(say("ตัว"), "tua");
        assert_eq!(say("สวน"), "suan");
        assert_eq!(say("สวย"), "suaj");
        assert_eq!(say("ผัวะ"), "pʰua");
    }

    #[test]
    fn phinthu_marks_clusters() {
        assert_eq!(say("ไคฺร"), "kʰraj");
        assert_eq!(say("ปฺลาย"), "plaːj");
        assert_eq!(say("ปฺระ-สาด"), "pra.saːt");
        assert_eq!(say("คฺวาม"), "kʰwaːm");
        assert_eq!(say("เกฺรง"), "kreːŋ");
        // Without phinthu the second letter is the vowel or the final.
        assert_eq!(say("ควน"), "kʰuan");
        assert_eq!(say("กร"), "kɔːn");
    }

    #[test]
    fn phinthu_marks_a_silent_leading_ho() {
        assert_eq!(say("ไหฺน"), "naj");
        assert_eq!(say("ไหฺม"), "maj");
        assert_eq!(say("หฺนัก"), "nak");
        assert_eq!(say("เหฺมียว"), "miaw");
        assert_eq!(say("หฺรอก"), "rɔːk");
        // A real ห is written plain.
        assert_eq!(say("หา"), "haː");
        assert_eq!(say("ห้อง"), "hɔːŋ");
    }

    #[test]
    fn mai_taikhu_shortens_any_vowel() {
        assert_eq!(say("เป็น"), "pen");
        assert_eq!(say("แม็้ว"), "mɛw");
        assert_eq!(say("เล็่ม"), "lem");
        assert_eq!(say("เงิ็น"), "ŋɤn");
        assert_eq!(say("น็้อด"), "nɔt");
        assert_eq!(say("ห็้อง"), "hɔŋ");
        // The same syllables without it are long.
        assert_eq!(say("เล่ม"), "leːm");
        assert_eq!(say("เงิน"), "ŋɤːn");
    }

    #[test]
    fn macron_and_separators() {
        assert_eq!(say("ค̄อฯ"), "kʰɔː");
        assert_eq!(say("ดุ-อ̄าฯ"), "du.ʔaː");
        assert_eq!(say("ขน–ลุก–ขน–ชัน"), "kʰon.luk.kʰon.t͡ɕʰan");
        assert_eq!(say("กอ ไก่"), "kɔː.kaj");
        assert_eq!(say("อะ-นา-คด-ตะ-"), "ʔa.naː.kʰot.ta");
    }

    #[test]
    fn loan_finals_fold() {
        assert_eq!(say("เค้ส"), "kʰeːt");
        assert_eq!(say("กฺร๊าฟ"), "kraːp");
        assert_eq!(say("เซ็กส"), "sek");
        assert_eq!(say("มันส"), "man");
        assert_eq!(say("ไอส-คฺรีม"), "ʔaj.kʰriːm");
        assert_eq!(say("มิก-กี้-เม้าส"), "mik.kiː.maw");
    }

    #[test]
    fn what_is_not_a_respelling_is_refused() {
        assert_eq!(say(""), "");
        assert_eq!(say("-"), "");
        assert_eq!(say("kon"), "");
        assert_eq!(say("หฺลาน+ตา"), "");
        assert_eq!(say("เล่น(เสียงสั้น)-แง่"), "");
        // Ordinary spelling with a silent letter is not phonemic.
        assert_eq!(say("จันทร์"), "");
    }
}
