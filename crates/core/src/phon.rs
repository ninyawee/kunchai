//! The sound inventory shared by every part of the engine.
//!
//! A Thai syllable, without tone, is an onset, an optional glide (the second consonant of a
//! cluster), a vowel with a length, and a coda. Thai spelling is turned into these (`thai`),
//! typed Latin is matched against these (`latin`), and the lexicon stores them (`lexicon`).
//! A syllable carries no tone. `Tone` names the five tones; `thai` works out the tone of each
//! syllable beside it (`thai::parse_ipa_toned`, `thai::read_respelling_toned`,
//! `thai::g2p_toned`), and the lexicon stores one tone beside each syllable of a reading
//! (`TonedReading`).

use crate::prelude::*;
use core::fmt;

macro_rules! sound_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident = $ipa:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
        #[repr(u8)]
        pub enum $name { $($(#[$vmeta])* $variant,)+ }

        impl $name {
            /// Every value, in id order.
            pub const ALL: &'static [$name] = &[$($name::$variant,)+];

            /// The number of values.
            pub const COUNT: usize = Self::ALL.len();

            /// Broad IPA for this sound, as Wiktionary writes Thai (empty for "none").
            pub const fn ipa(self) -> &'static str {
                match self { $($name::$variant => $ipa,)+ }
            }

            /// The value with this id, if there is one.
            pub const fn from_id(id: u8) -> Option<$name> {
                if (id as usize) < Self::ALL.len() { Some(Self::ALL[id as usize]) } else { None }
            }

            /// The id of this value: its position in `ALL`.
            pub const fn id(self) -> u8 { self as u8 }
        }
    };
}

sound_enum! {
    /// The first consonant of a syllable. `None` is a syllable that starts with a vowel (อ).
    Onset {
        None = "",
        /// ก
        K = "k",
        /// ข ค ฆ
        Kh = "kʰ",
        /// ง
        Ng = "ŋ",
        /// จ
        C = "t͡ɕ",
        /// ฉ ช ฌ
        Ch = "t͡ɕʰ",
        /// ซ ศ ษ ส
        S = "s",
        /// ย ญ
        Y = "j",
        /// ด ฎ
        D = "d",
        /// ต ฏ
        T = "t",
        /// ถ ท ธ ฐ ฑ ฒ
        Th = "tʰ",
        /// น ณ
        N = "n",
        /// บ
        B = "b",
        /// ป
        P = "p",
        /// ผ พ ภ
        Ph = "pʰ",
        /// ฝ ฟ
        F = "f",
        /// ม
        M = "m",
        /// ร
        R = "r",
        /// ล ฬ
        L = "l",
        /// ว
        W = "w",
        /// ห ฮ
        H = "h",
    }
}

sound_enum! {
    /// The second consonant of a cluster (กร กล กว ...), or none.
    Glide {
        None = "",
        R = "r",
        L = "l",
        W = "w",
    }
}

sound_enum! {
    /// Vowel quality. The three diphthongs are always stored long.
    Vowel {
        /// อะ อา
        A = "a",
        /// อิ อี
        I = "i",
        /// อึ อือ
        Ue = "ɯ",
        /// อุ อู
        U = "u",
        /// เอะ เอ
        E = "e",
        /// แอะ แอ
        Ae = "ɛ",
        /// โอะ โอ, and the unwritten vowel of คน
        O = "o",
        /// เอาะ ออ
        Oo = "ɔ",
        /// เออะ เออ
        Oe = "ɤ",
        /// เอีย
        Ia = "ia",
        /// เอือ
        Uea = "ɯa",
        /// อัว
        Ua = "ua",
    }
}

sound_enum! {
    /// The final sound of a syllable. Thai has eight, plus none.
    /// Loan finals fold into these: s, ch -> T; l, r -> N; f -> P.
    Coda {
        None = "",
        K = "k",
        T = "t",
        P = "p",
        N = "n",
        M = "m",
        Ng = "ŋ",
        /// ย, and the glide of ไ ใ
        Y = "j",
        /// ว, and the glide of เ-า
        W = "w",
    }
}

sound_enum! {
    /// The five tones of Thai, by how the syllable is said, not by the mark it is written with
    /// (ค่ะ is said falling). The ids are the digits a user types after a syllable. `ipa` gives
    /// the Chao tone letters of Wiktionary's broad notation.
    Tone {
        /// สามัญ
        Mid = "˧",
        /// เอก
        Low = "˨˩",
        /// โท
        Falling = "˥˩",
        /// ตรี
        High = "˦˥",
        /// จัตวา
        Rising = "˩˩˦",
    }
}

impl Tone {
    /// The English name: mid, low, falling, high, rising.
    pub const fn name(self) -> &'static str {
        match self {
            Tone::Mid => "mid",
            Tone::Low => "low",
            Tone::Falling => "falling",
            Tone::High => "high",
            Tone::Rising => "rising",
        }
    }

    /// The Thai name: สามัญ, เอก, โท, ตรี, จัตวา.
    pub const fn thai_name(self) -> &'static str {
        match self {
            Tone::Mid => "สามัญ",
            Tone::Low => "เอก",
            Tone::Falling => "โท",
            Tone::High => "ตรี",
            Tone::Rising => "จัตวา",
        }
    }

    /// Reads the tone letters after a syllable. Besides the broad forms `ipa` gives, the
    /// narrow notation some Thai-edition entries are typed in writes low ˩, high ˥ and rising
    /// ˩˥. `None` for anything else, the empty string included.
    pub fn from_letters(letters: &str) -> Option<Tone> {
        Some(match letters {
            "˧" => Tone::Mid,
            "˨˩" | "˩" => Tone::Low,
            "˥˩" => Tone::Falling,
            "˦˥" | "˥" => Tone::High,
            "˩˩˦" | "˩˥" => Tone::Rising,
            _ => return None,
        })
    }
}

impl Vowel {
    /// True for เอีย เอือ อัว, which have no short/long contrast worth keeping.
    pub const fn is_diphthong(self) -> bool {
        matches!(self, Vowel::Ia | Vowel::Uea | Vowel::Ua)
    }
}

/// One toneless syllable, packed into 16 bits.
///
/// Layout, from the low bit: coda 4, long 1, vowel 4, glide 2, onset 5. The packing is part of
/// the lexicon file format, so it does not change without a lexicon version bump.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Syl(u16);

impl Syl {
    /// Builds a syllable. A diphthong is always stored long, whatever `long` says.
    pub const fn new(onset: Onset, glide: Glide, vowel: Vowel, long: bool, coda: Coda) -> Syl {
        let long = long || vowel.is_diphthong();
        Syl((onset as u16) << 11
            | (glide as u16) << 9
            | (vowel as u16) << 5
            | (long as u16) << 4
            | coda as u16)
    }

    /// The packed value, as stored in a lexicon file.
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Reads a packed value. `None` if any field is out of range, or it is a short diphthong.
    pub const fn from_bits(bits: u16) -> Option<Syl> {
        let onset = Onset::from_id((bits >> 11) as u8);
        let glide = Glide::from_id(((bits >> 9) & 0b11) as u8);
        let vowel = Vowel::from_id(((bits >> 5) & 0b1111) as u8);
        let coda = Coda::from_id((bits & 0b1111) as u8);
        let long = bits & 0b1_0000 != 0;
        match (onset, glide, vowel, coda) {
            (Some(_), Some(_), Some(vowel), Some(_)) => {
                if vowel.is_diphthong() && !long {
                    None
                } else {
                    Some(Syl(bits))
                }
            }
            _ => None,
        }
    }

    pub const fn onset(self) -> Onset {
        Onset::ALL[(self.0 >> 11) as usize]
    }

    pub const fn glide(self) -> Glide {
        Glide::ALL[((self.0 >> 9) & 0b11) as usize]
    }

    pub const fn vowel(self) -> Vowel {
        Vowel::ALL[((self.0 >> 5) & 0b1111) as usize]
    }

    pub const fn is_long(self) -> bool {
        self.0 & 0b1_0000 != 0
    }

    pub const fn coda(self) -> Coda {
        Coda::ALL[(self.0 & 0b1111) as usize]
    }

    /// The same syllable with the other vowel length. A diphthong is returned unchanged.
    pub const fn with_long(self, long: bool) -> Syl {
        Syl::new(self.onset(), self.glide(), self.vowel(), long, self.coda())
    }
}

/// Broad IPA without tone: `kʰon`, `pʰɔː`, `kʰraj`, `ʔaː`. A long diphthong is written bare.
impl fmt::Display for Syl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let onset = if self.onset() == Onset::None {
            "ʔ"
        } else {
            self.onset().ipa()
        };
        let length = if self.is_long() && !self.vowel().is_diphthong() {
            "ː"
        } else {
            ""
        };
        write!(
            f,
            "{onset}{}{}{length}{}",
            self.glide().ipa(),
            self.vowel().ipa(),
            self.coda().ipa()
        )
    }
}

impl fmt::Debug for Syl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Syl({self})")
    }
}

/// One way to say a word: its syllables, and how much less likely this reading is than the
/// word's best one. `penalty` is 0.0 for a dictionary pronunciation and greater for a guess.
#[derive(Clone, PartialEq, Debug)]
pub struct Reading {
    pub syls: Vec<Syl>,
    pub penalty: f32,
}

/// One way to say a word as the lexicon stores it: the syllables, the tone each is said with,
/// and the penalty of a `Reading`. Two ways to say a word that differ only in tone (เขา said
/// rising or high) are two of these.
#[derive(Clone, PartialEq, Debug)]
pub struct TonedReading {
    pub syls: Vec<Syl>,
    /// One tone for each syllable, in order.
    pub tones: Vec<Tone>,
    pub penalty: f32,
}

/// Writes syllables joined by dots, for messages and tests: `ʔa.naː.kʰot`.
pub fn show(syls: &[Syl]) -> String {
    let mut out = String::new();
    for (i, syl) in syls.iter().enumerate() {
        if i > 0 {
            out.push('.');
        }
        out.push_str(&syl.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_syllable_survives_packing() {
        let mut count = 0u32;
        for &onset in Onset::ALL {
            for &glide in Glide::ALL {
                for &vowel in Vowel::ALL {
                    for long in [false, true] {
                        for &coda in Coda::ALL {
                            let syl = Syl::new(onset, glide, vowel, long, coda);
                            assert_eq!(syl.onset(), onset);
                            assert_eq!(syl.glide(), glide);
                            assert_eq!(syl.vowel(), vowel);
                            assert_eq!(syl.is_long(), long || vowel.is_diphthong());
                            assert_eq!(syl.coda(), coda);
                            assert_eq!(Syl::from_bits(syl.bits()), Some(syl));
                            count += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(count, 21 * 4 * 12 * 2 * 9);
    }

    #[test]
    fn out_of_range_bits_are_refused() {
        // Onset id 21 does not exist.
        assert_eq!(Syl::from_bits(21 << 11), None);
        // Coda id 9 does not exist.
        assert_eq!(Syl::from_bits(9), None);
        // Vowel id 12 does not exist.
        assert_eq!(Syl::from_bits(12 << 5), None);
        // A short diphthong is not a value `new` can make.
        assert_eq!(Syl::from_bits((Vowel::Ia as u16) << 5), None);
    }

    #[test]
    fn tones_have_the_ids_users_type() {
        let ids: Vec<(u8, &str)> = Tone::ALL.iter().map(|t| (t.id(), t.name())).collect();
        assert_eq!(
            ids,
            [
                (0, "mid"),
                (1, "low"),
                (2, "falling"),
                (3, "high"),
                (4, "rising")
            ]
        );
        for &tone in Tone::ALL {
            assert_eq!(Tone::from_id(tone.id()), Some(tone));
            assert_eq!(Tone::from_letters(tone.ipa()), Some(tone));
        }
        assert_eq!(Tone::from_id(5), None);
        assert_eq!(Tone::from_letters("˩"), Some(Tone::Low));
        assert_eq!(Tone::from_letters("˥"), Some(Tone::High));
        assert_eq!(Tone::from_letters("˩˥"), Some(Tone::Rising));
        assert_eq!(Tone::from_letters(""), None);
        assert_eq!(Tone::from_letters("˧˧"), None);
        assert_eq!(Tone::Falling.thai_name(), "โท");
    }

    #[test]
    fn displays_as_broad_ipa() {
        let khon = Syl::new(Onset::Kh, Glide::None, Vowel::O, false, Coda::N);
        let pho = Syl::new(Onset::Ph, Glide::None, Vowel::Oo, true, Coda::None);
        let khrai = Syl::new(Onset::Kh, Glide::R, Vowel::A, false, Coda::Y);
        let a = Syl::new(Onset::None, Glide::None, Vowel::A, false, Coda::None);
        let miao = Syl::new(Onset::M, Glide::None, Vowel::Ia, false, Coda::W);
        assert_eq!(khon.to_string(), "kʰon");
        assert_eq!(pho.to_string(), "pʰɔː");
        assert_eq!(khrai.to_string(), "kʰraj");
        assert_eq!(miao.to_string(), "miaw");
        assert_eq!(show(&[a, khon]), "ʔa.kʰon");
    }
}
