//! A made-up lexicon of any size, drawn from a fixed seed, for the tests that need more
//! words than a hand can write: the speed gates and the checks over many buffers.
//!
//! Syllables are made from sounds with frequencies like Thai's, and words from syllables with
//! a skew that gives the commonest syllable some thirty one-syllable words when there are
//! 60,000 words, as toneless Thai has. Each word comes with the way this user would type it
//! (bare `k p t`, no vowel length), so a buffer of them is as ambiguous as real input.
//!
//! Tones are not drawn: each follows from the word's number, the syllable and its place, so
//! the words and their sounds are what they were before the lexicon held tones. Every
//! seventh word is also said a second way that differs only in tone.

use kunchai_core::lexicon::LexiconBuilder;
use kunchai_core::phon::{Coda, Glide, Onset, Syl, Tone, TonedReading, Vowel};

/// A repeatable source of numbers: the same seed gives the same run.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number in `0..1`.
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// An index below `len`, low indexes far likelier: the higher `skew`, the more so.
    pub fn skewed(&mut self, len: usize, skew: f64) -> usize {
        ((self.unit().powf(skew) * len as f64) as usize).min(len - 1)
    }

    /// One of `choices`, each as likely as its weight.
    pub fn weighted<T: Copy>(&mut self, choices: &[(T, u32)]) -> T {
        let total: u32 = choices.iter().map(|choice| choice.1).sum();
        let mut left = (self.next() % u64::from(total)) as u32;
        for &(value, weight) in choices {
            if left < weight {
                return value;
            }
            left -= weight;
        }
        choices[0].0
    }
}

#[rustfmt::skip]
const ONSETS: &[(Onset, u32)] = &[
    (Onset::K, 9), (Onset::Kh, 9), (Onset::T, 6), (Onset::Th, 7), (Onset::P, 6),
    (Onset::Ph, 6), (Onset::S, 8), (Onset::N, 7), (Onset::M, 6), (Onset::R, 6),
    (Onset::L, 6), (Onset::C, 5), (Onset::Ch, 5), (Onset::H, 4), (Onset::W, 4),
    (Onset::Y, 3), (Onset::D, 4), (Onset::B, 4), (Onset::Ng, 2), (Onset::F, 1),
    (Onset::None, 4),
];

#[rustfmt::skip]
const VOWELS: &[(Vowel, u32)] = &[
    (Vowel::A, 30), (Vowel::I, 10), (Vowel::Ue, 4), (Vowel::U, 8), (Vowel::E, 7),
    (Vowel::Ae, 5), (Vowel::O, 10), (Vowel::Oo, 9), (Vowel::Oe, 3), (Vowel::Ia, 5),
    (Vowel::Uea, 3), (Vowel::Ua, 4),
];

#[rustfmt::skip]
const CODAS: &[(Coda, u32)] = &[
    (Coda::None, 30), (Coda::N, 12), (Coda::Ng, 12), (Coda::K, 8), (Coda::T, 8),
    (Coda::P, 4), (Coda::M, 7), (Coda::Y, 10), (Coda::W, 9),
];

fn syllable(random: &mut Random) -> Syl {
    let onset = random.weighted(ONSETS);
    let glides: &[(Glide, u32)] = match onset {
        Onset::K | Onset::Kh => &[
            (Glide::None, 80),
            (Glide::R, 9),
            (Glide::L, 7),
            (Glide::W, 4),
        ],
        Onset::P | Onset::Ph => &[(Glide::None, 84), (Glide::R, 9), (Glide::L, 7)],
        Onset::T => &[(Glide::None, 92), (Glide::R, 8)],
        _ => &[(Glide::None, 1)],
    };
    let glide = random.weighted(glides);
    let long = random.next().is_multiple_of(2);
    Syl::new(
        onset,
        glide,
        random.weighted(VOWELS),
        long,
        random.weighted(CODAS),
    )
}

/// The syllable as this user would type it: no aspiration marks, no vowel length.
fn typed(syl: Syl, out: &mut String) {
    out.push_str(match syl.onset() {
        Onset::None => "",
        Onset::K | Onset::Kh => "k",
        Onset::Ng => "ng",
        Onset::C => "j",
        Onset::Ch => "ch",
        Onset::S => "s",
        Onset::Y => "y",
        Onset::D => "d",
        Onset::T | Onset::Th => "t",
        Onset::N => "n",
        Onset::B => "b",
        Onset::P | Onset::Ph => "p",
        Onset::F => "f",
        Onset::M => "m",
        Onset::R => "r",
        Onset::L => "l",
        Onset::W => "w",
        Onset::H => "h",
    });
    out.push_str(match syl.glide() {
        Glide::None => "",
        Glide::R => "r",
        Glide::L => "l",
        Glide::W => "w",
    });
    out.push_str(match syl.vowel() {
        Vowel::A => "a",
        Vowel::I => "i",
        Vowel::Ue => "ue",
        Vowel::U => "u",
        Vowel::E => "e",
        Vowel::Ae => "ae",
        Vowel::O | Vowel::Oo => "o",
        Vowel::Oe => "er",
        Vowel::Ia => "ia",
        Vowel::Uea => "uea",
        Vowel::Ua => "ua",
    });
    out.push_str(match syl.coda() {
        Coda::None => "",
        Coda::K => "k",
        Coda::T => "t",
        Coda::P => "p",
        Coda::N => "n",
        Coda::M => "m",
        Coda::Ng => "ng",
        Coda::Y => "i",
        Coda::W => "o",
    });
}

/// A Thai-script name for word `number`, different for every number.
fn name(mut number: usize) -> String {
    let letters: Vec<char> = "กขคงจฉชซดตถทนบปผพฟมยรลวสหอ".chars().collect();
    let mut text = String::new();
    loop {
        text.push(letters[number % letters.len()]);
        number /= letters.len();
        if number == 0 {
            return text;
        }
    }
}

/// A lexicon file and how each of its words is typed.
pub struct Made {
    pub bytes: Vec<u8>,
    /// Each word as typed, commonest words first.
    pub spellings: Vec<String>,
    /// The same words typed with the tone digit of their first reading after every syllable.
    pub toned: Vec<String>,
}

/// The tones word `number` is said with when its syllables are `syls`; `shift` gives another
/// way to say the same syllables.
fn tones_of(number: usize, syls: &[Syl], shift: usize) -> Vec<Tone> {
    (syls.iter().enumerate())
        .map(|(at, syl)| {
            Tone::ALL[(number + at * 3 + usize::from(syl.bits()) + shift) % Tone::COUNT]
        })
        .collect()
}

/// A lexicon of `words` words, a third of them with a second reading, and about `pairs`
/// word pairs.
pub fn make_lexicon(words: usize, pairs: usize) -> Made {
    make(words, pairs, true)
}

/// The same lexicon as it was before the lexicon held tones: every syllable said mid, and no
/// word said a second way that differs only in tone. Without tone digits in the buffer an
/// engine over it must answer exactly as one over `make_lexicon`.
pub fn make_lexicon_without_tones(words: usize, pairs: usize) -> Made {
    make(words, pairs, false)
}

fn make(words: usize, pairs: usize, with_tones: bool) -> Made {
    let tones_of = |number: usize, syls: &[Syl], shift: usize| match with_tones {
        true => tones_of(number, syls, shift),
        false => vec![Tone::Mid; syls.len()],
    };
    let mut random = Random(0x853c_49e6_748f_ea9b);
    let mut inventory: Vec<Syl> = Vec::new();
    while inventory.len() < 2_600 {
        let syl = syllable(&mut random);
        if !inventory.contains(&syl) {
            inventory.push(syl);
        }
    }

    let mut builder = LexiconBuilder::new();
    let mut ids = Vec::with_capacity(words);
    let mut spellings = vec![String::new(); words];
    let mut toned = vec![String::new(); words];
    let mut tokens = 0u64;
    for number in 0..words {
        let length = random.weighted(&[(1usize, 9), (2, 38), (3, 28), (4, 15), (5, 6), (6, 4)]);
        let said = |random: &mut Random| -> Vec<Syl> {
            (0..length)
                .map(|_| inventory[random.skewed(inventory.len(), 1.5)])
                .collect()
        };
        let syls = said(&mut random);
        // The word's place in the order of frequency, a fixed shuffle of its number.
        let rank = number * 7919 % words;
        let formal = (3_000_000 / (rank + 1)) as u32;
        let casual = (400_000 / ((rank * 31 + 7) % words + 1)) as u32;
        tokens += u64::from(formal);
        typed_word(&syls, &mut spellings[rank]);
        let first_tones = tones_of(number, &syls, 0);
        for (&syl, tone) in syls.iter().zip(&first_tones) {
            typed(syl, &mut toned[rank]);
            toned[rank].push(char::from(b'0' + tone.id()));
        }
        let other_tones = (with_tones && number % 7 == 0).then(|| TonedReading {
            syls: syls.clone(),
            tones: tones_of(number, &syls, 2),
            penalty: 0.0,
        });
        let mut readings = vec![TonedReading {
            syls,
            tones: first_tones,
            penalty: 0.0,
        }];
        if number % 3 == 0 {
            let syls = said(&mut random);
            readings.push(TonedReading {
                tones: tones_of(number, &syls, 1),
                syls,
                penalty: 1.5,
            });
        }
        readings.extend(other_tones);
        ids.push(builder.add_word(&name(number), formal, casual, &readings));
    }
    builder.set_totals(tokens * 2, tokens / 5);
    builder.set_sentences(tokens / 8, tokens / 40);

    // Pairs: common words are seen before and after many others.
    let by_rank: Vec<usize> = {
        let mut order = vec![0; words];
        for number in 0..words {
            order[number * 7919 % words] = number;
        }
        order
    };
    for _ in 0..pairs + pairs / 8 {
        let prev = ids[by_rank[random.skewed(words, 3.0)]];
        let next = ids[by_rank[random.skewed(words, 3.0)]];
        let count = 5 + (random.next() % 40) as u32;
        match random.next() % 50 {
            0 => builder.add_bigram(None, next, count, count / 6),
            1 => builder.add_bigram(prev, None, count, count / 6),
            _ => builder.add_bigram(prev, next, count, count / 6),
        }
    }
    Made {
        bytes: builder.build(),
        spellings,
        toned,
    }
}

/// The word as this user would type it, added to `out`.
fn typed_word(syls: &[Syl], out: &mut String) {
    for &syl in syls {
        typed(syl, out);
    }
}
