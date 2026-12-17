//! The written vowels of Thai: which signs around a consonant spell which vowel, and whether
//! a final consonant may follow. Ordinary spelling (`g2p`) and Wiktionary's respelling
//! (`respelling`) share this table; they differ in how they find the onset and the final.

use super::chars::{MAI_TAIKHU, is_post_vowel, is_vowel_mark};
use crate::phon::{Coda, Vowel};
use crate::prelude::*;

/// Whether a final consonant follows a written vowel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Finals {
    /// The vowel ends the syllable: กะ, ไป, เรา, น้ำ.
    Never,
    /// A final may follow: มา or มาก.
    Optional,
    /// A final must follow: มัน, เป็น, คืน.
    Required,
    /// ◌รร, read a: a final may follow (ธรรม), and without one the syllable ends in n (สรร).
    RoHan,
    /// No vowel is written and a final must follow: คน is read with o, กร with ɔː and n.
    Unwritten,
}

/// One way to read the vowel signs that follow an onset.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rime {
    /// Position after the last vowel sign.
    pub end: usize,
    pub vowel: Vowel,
    pub long: bool,
    /// The final the vowel sign itself spells (ไ◌ j, เ◌า w, ◌ำ m), or none.
    pub coda: Coda,
    pub finals: Finals,
    /// Final letters ordinary spelling does not write after this vowel. เ◌ย is its own vowel,
    /// so ย is not a final of เ◌; ◌ิว is fine but ◌ิย is not.
    pub not_after: &'static [char],
    /// Extra cost of this reading in `g2p`, in hundredths. An unwritten vowel is costed there.
    pub cost: i32,
}

const NO_Y: &[char] = &['ย'];
const NO_W: &[char] = &['ว'];
const NO_YW: &[char] = &['ย', 'ว'];

/// Lists the readings of the vowel signs at `s[j..]`, where the onset ends at `j` and `pre`
/// is the vowel written before the onset, if any. `s` holds no tone marks. Readings come
/// most specific first: the first one that fits the rest of a respelt syllable is the right
/// one.
pub(super) fn rimes(s: &[char], j: usize, pre: Option<char>, out: &mut Vec<Rime>) {
    out.clear();
    let mut k = j;
    let mark = s.get(k).copied().filter(|&c| is_vowel_mark(c));
    if mark.is_some() {
        k += 1;
        if s.get(k).is_some_and(|&c| is_vowel_mark(c)) {
            return;
        }
    }
    let at = |text: &str| {
        text.chars()
            .enumerate()
            .all(|(offset, c)| s.get(k + offset) == Some(&c))
    };
    let mut add = |len: usize, vowel, long, coda, finals, not_after: &'static [char], cost| {
        out.push(Rime {
            end: k + len,
            vowel,
            long,
            coda,
            finals,
            not_after,
            cost,
        });
    };
    use Finals::{Never, Optional, Required, RoHan, Unwritten};
    let none = Coda::None;
    match (pre, mark) {
        (None, Some('ั')) => {
            if at("วะ") {
                add(2, Vowel::Ua, true, none, Never, &[], 0);
            }
            if at("ว") {
                add(1, Vowel::Ua, true, none, Never, &[], 0);
            }
            add(0, Vowel::A, false, none, Required, NO_W, 0);
        }
        (None, Some('ิ')) => add(0, Vowel::I, false, none, Optional, NO_Y, 0),
        (None, Some('ี')) => add(0, Vowel::I, true, none, Optional, NO_Y, 0),
        (None, Some('ึ')) => add(0, Vowel::Ue, false, none, Optional, NO_W, 0),
        (None, Some('ื')) => {
            if at("อ") {
                add(1, Vowel::Ue, true, none, Never, &[], 0);
            }
            add(0, Vowel::Ue, true, none, Required, NO_W, 0);
        }
        (None, Some('ุ')) => add(0, Vowel::U, false, none, Optional, NO_W, 0),
        (None, Some('ู')) => add(0, Vowel::U, true, none, Optional, NO_W, 0),
        (None, Some(MAI_TAIKHU)) => {
            if at("อ") {
                add(1, Vowel::Oo, false, none, Required, &[], 0);
            }
        }
        (None, None) => {
            if at("ะ") {
                add(1, Vowel::A, false, none, Never, &[], 0);
            }
            if at("า") {
                add(1, Vowel::A, true, none, Optional, &[], 0);
            }
            if at("ำ") {
                add(1, Vowel::A, false, Coda::M, Never, &[], 0);
            }
            if at("อ") {
                add(1, Vowel::Oo, true, none, Optional, NO_W, 0);
            }
            if at("ว") {
                add(1, Vowel::Ua, true, none, Required, NO_W, 0);
            }
            if at("รร") {
                add(2, Vowel::A, false, none, RoHan, NO_YW, 0);
            }
            add(0, Vowel::O, false, none, Unwritten, NO_YW, 0);
        }
        (Some('เ'), Some('ี')) if at("ย") => {
            if at("ยะ") {
                add(2, Vowel::Ia, true, none, Never, &[], 0);
            }
            add(1, Vowel::Ia, true, none, Optional, NO_Y, 0);
        }
        (Some('เ'), Some('ื')) if at("อ") => {
            if at("อะ") {
                add(2, Vowel::Uea, true, none, Never, &[], 0);
            }
            add(1, Vowel::Uea, true, none, Optional, NO_W, 0);
        }
        (Some('เ'), Some('ิ')) => add(0, Vowel::Oe, true, none, Required, NO_W, 0),
        (Some('เ'), Some(MAI_TAIKHU)) => add(0, Vowel::E, false, none, Required, NO_Y, 0),
        (Some('เ'), None) => {
            if at("าะ") {
                add(2, Vowel::Oo, false, none, Never, &[], 0);
            }
            if at("า") {
                add(1, Vowel::A, false, Coda::W, Never, &[], 0);
            }
            if at("อะ") {
                add(2, Vowel::Oe, false, none, Never, &[], 0);
            }
            if at("อ") {
                add(1, Vowel::Oe, true, none, Optional, NO_YW, 0);
            }
            if at("ะ") {
                add(1, Vowel::E, false, none, Never, &[], 0);
            }
            if at("ย") {
                add(1, Vowel::Oe, true, Coda::Y, Never, &[], 0);
            }
            add(0, Vowel::E, true, none, Optional, NO_Y, 0);
        }
        (Some('แ'), Some(MAI_TAIKHU)) => add(0, Vowel::Ae, false, none, Required, NO_Y, 0),
        (Some('แ'), None) => {
            if at("ะ") {
                add(1, Vowel::Ae, false, none, Never, &[], 0);
            }
            add(0, Vowel::Ae, true, none, Optional, NO_Y, 0);
        }
        (Some('โ'), None) => {
            if at("ะ") {
                add(1, Vowel::O, false, none, Never, &[], 0);
            }
            add(0, Vowel::O, true, none, Optional, NO_W, 0);
        }
        (Some(sign @ ('ไ' | 'ใ')), None) => {
            // ไทย, อธิปไตย: a ย that carries nothing after ไ◌ is part of the vowel.
            let bare_yo = at("ย")
                && !s
                    .get(k + 1)
                    .is_some_and(|&c| is_vowel_mark(c) || is_post_vowel(c));
            if sign == 'ไ' && bare_yo {
                add(1, Vowel::A, false, Coda::Y, Never, &[], 0);
            }
            add(0, Vowel::A, false, Coda::Y, Never, &[], 5);
        }
        _ => {}
    }
}
