//! The tone a written Thai syllable is said with, by the rules of the script.
//!
//! Three things decide it: the class of the consonant that sets the tone (high, mid or low),
//! the tone mark, and whether the syllable is live or dead. A dead syllable ends in a stop
//! (k, t, p) or in a short vowel with no final; every other one is live. With no mark:
//!
//! | class | live | dead, short vowel | dead, long vowel |
//! |---|---|---|---|
//! | high | rising | low | low |
//! | mid | mid | low | low |
//! | low | mid | high | falling |
//!
//! Mai ek (◌่) gives low after a high or mid consonant and falling after a low one; mai tho
//! (◌้) gives falling and high. Mai tri (◌๊) and mai chattawa (◌๋) are written on mid
//! consonants for high and rising; they are read so on any consonant, which is what loan
//! spellings and chat spellings that put them elsewhere mean (ช๊อป, เด๋ว).
//!
//! Which consonant sets the tone, and whether a syllable is written dead, is for the readers
//! (`respelling`, `g2p`) to say: a silent leading ห or อ sets it for the sonorant after it
//! (หมา, อยู่), and in ordinary spelling a high or mid consonant read with an unwritten a may
//! set it for the sonorant after it (ขนม, ตลาด).

use super::chars::{Class, MAI_CHATTAWA, MAI_EK, MAI_THO, MAI_TRI};
use crate::phon::{Coda, Syl, Tone};

/// Whether a syllable is live or dead, and if dead whether its vowel is short.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Life {
    Live,
    DeadShort,
    DeadLong,
}

/// A syllable is dead when it ends in a stop, or in a short vowel with no final.
/// `sara_a` says the spelling closes it with ◌ะ, which makes a diphthong short (ผัวะ,
/// เกี๊ยะ), though a `Syl` always stores one long. `glottal` says a respelling closes a long
/// vowel with a glottal stop (ฯ), which makes it dead.
pub(super) fn life(syl: Syl, sara_a: bool, glottal: bool) -> Life {
    let short = sara_a || !syl.is_long();
    match (syl.coda(), short) {
        (Coda::K | Coda::T | Coda::P | Coda::None, true) => Life::DeadShort,
        (Coda::K | Coda::T | Coda::P, false) => Life::DeadLong,
        (Coda::None, false) if glottal => Life::DeadLong,
        _ => Life::Live,
    }
}

/// The tone of a syllable by rule, from the class of the consonant that sets it, its tone
/// mark if any, and its life.
pub(super) fn by_rule(class: Class, mark: Option<char>, life: Life) -> Tone {
    match (mark, class, life) {
        (Some(MAI_EK), Class::Low, _) => Tone::Falling,
        (Some(MAI_EK), _, _) => Tone::Low,
        (Some(MAI_THO), Class::Low, _) => Tone::High,
        (Some(MAI_THO), _, _) => Tone::Falling,
        (Some(MAI_TRI), _, _) => Tone::High,
        (Some(MAI_CHATTAWA), _, _) => Tone::Rising,
        (_, Class::High, Life::Live) => Tone::Rising,
        (_, Class::Mid | Class::Low, Life::Live) => Tone::Mid,
        (_, Class::High | Class::Mid, _) => Tone::Low,
        (_, Class::Low, Life::DeadShort) => Tone::High,
        (_, Class::Low, Life::DeadLong) => Tone::Falling,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phon::{Glide, Onset, Vowel};

    fn syl(vowel: Vowel, long: bool, coda: Coda) -> Syl {
        Syl::new(Onset::K, Glide::None, vowel, long, coda)
    }

    fn tone(class: Class, mark: Option<char>, syl: Syl) -> Tone {
        by_rule(class, mark, life(syl, false, false))
    }

    #[test]
    fn the_table() {
        use Class::*;
        let live = syl(Vowel::A, true, Coda::None);
        let short_dead = syl(Vowel::A, false, Coda::None);
        let long_dead = syl(Vowel::A, true, Coda::K);
        assert_eq!(tone(High, None, live), Tone::Rising);
        assert_eq!(tone(High, None, short_dead), Tone::Low);
        assert_eq!(tone(High, None, long_dead), Tone::Low);
        assert_eq!(tone(Mid, None, live), Tone::Mid);
        assert_eq!(tone(Mid, None, short_dead), Tone::Low);
        assert_eq!(tone(Low, None, live), Tone::Mid);
        assert_eq!(tone(Low, None, short_dead), Tone::High);
        assert_eq!(tone(Low, None, long_dead), Tone::Falling);
        assert_eq!(tone(Low, Some(MAI_EK), short_dead), Tone::Falling);
        assert_eq!(tone(Low, Some(MAI_THO), live), Tone::High);
        assert_eq!(tone(High, Some(MAI_EK), live), Tone::Low);
        assert_eq!(tone(Mid, Some(MAI_THO), live), Tone::Falling);
        assert_eq!(tone(Mid, Some(MAI_TRI), short_dead), Tone::High);
        assert_eq!(tone(Mid, Some(MAI_CHATTAWA), live), Tone::Rising);
    }

    #[test]
    fn life_of_a_syllable() {
        assert_eq!(
            life(syl(Vowel::A, false, Coda::Y), false, false),
            Life::Live
        );
        assert_eq!(
            life(syl(Vowel::A, false, Coda::M), false, false),
            Life::Live
        );
        assert_eq!(
            life(syl(Vowel::A, false, Coda::P), false, false),
            Life::DeadShort
        );
        assert_eq!(
            life(syl(Vowel::A, true, Coda::P), false, false),
            Life::DeadLong
        );
        assert_eq!(
            life(syl(Vowel::Ua, true, Coda::None), false, false),
            Life::Live
        );
        assert_eq!(
            life(syl(Vowel::Ua, true, Coda::None), true, false),
            Life::DeadShort
        );
        // เรียก is long and dead; ผัวะ short and dead.
        assert_eq!(
            life(syl(Vowel::Ia, true, Coda::K), false, false),
            Life::DeadLong
        );
        assert_eq!(
            tone(Class::Low, None, syl(Vowel::Ia, true, Coda::K)),
            Tone::Falling
        );
        let pua = life(syl(Vowel::Ua, true, Coda::None), true, false);
        assert_eq!(by_rule(Class::Low, None, pua), Tone::High);
    }
}
